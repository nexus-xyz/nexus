use std::{rc::Rc, sync::Arc, time::Duration};

use futures::StreamExt;
use gpui_kit::{Entity, Modifiers, Task, TestAppContext, VisualTestContext};
use nexus_desktop_models::code_picker::PanelItem;
use nexus_desktop_new_session::panel_state::PanelEvent;
use nexus_workbench::{
    agent_models::Model,
    api::AgentInfo,
    event::{Decision, Effort, PermissionMode, SessionAgent, StoredEvent, WbEvent},
};

use crate::code::{Block, CodeProject, CodeSession};
use crate::code_run::{CodeEvent, CodeRunner, PickerFixture, runtime};
use crate::workspace::{
    Auth, View, Workspace,
    machine_source::MachineSource,
    navigation::test_backend::BackendProbe,
    new_code::{CodeForm, LaunchMenu},
    overlay::Overlay,
};

/// The limit is for a test that hangs, not for speed: a busy runner can stop a test for seconds.
const WAIT: Duration = Duration::from_secs(60);

fn wait_for_events<T>(runner: &CodeRunner, id: &str, ready: impl Fn(&[StoredEvent]) -> Option<T>) -> T {
    runtime().block_on(async {
        tokio::time::timeout(WAIT, async {
            loop {
                let events = runner.session_events(id.into()).await.unwrap().unwrap();
                if let Some(result) = ready(&events) {
                    return result;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the offline ACP peer reached the expected transcript state")
    })
}

async fn wait_for_view(cx: &mut VisualTestContext, workspace: &Entity<Workspace>, ready: impl Fn(&Workspace) -> bool) {
    let executor = cx.update(|_, cx| cx.background_executor().clone());
    let deadline = std::time::Instant::now() + WAIT;
    while !workspace.read_with(cx, |workspace, _| ready(workspace)) {
        assert!(
            std::time::Instant::now() < deadline,
            "the workspace reached the expected view state"
        );
        cx.run_until_parked();
        executor.timer(Duration::from_millis(10)).await;
    }
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn type_and_send(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, text: &str, now: bool) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace
            .composer
            .text
            .update(cx, |input, cx| input.set_value(text, window, cx));
        workspace.submit_now(now, window, cx);
    });
}

#[gpui_kit::test]
async fn approved_profile_runs_the_composer_and_its_approval_card(cx: &mut TestAppContext) {
    let data = tempfile::tempdir().unwrap();
    let PickerFixture {
        runner,
        mut events,
        project,
        profile,
    } = runtime().block_on(PickerFixture::new(data.path()));
    let runner = Rc::new(runner);
    let _agents = crate::code_run::fixture_agents(Vec::new());
    cx.executor().allow_parking();
    cx.update(gpui_kit::init);
    let (_, code_events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(BackendProbe::new()),
            code_events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace.auth = Auth::SignedIn;
        workspace.code_scope = Some(PickerFixture::SCOPE.into());
        workspace.code_form = CodeForm::default();
        workspace.code_form.project = Some(project.clone());
        workspace.code_form.agent = SessionAgent::Codex;
        workspace.code_form.model = Some("gpt-test".into());
        workspace.code_form.effort = Some(Effort::High);
        workspace.code_form.mode = PermissionMode::Plan;
        workspace.code_form.worktree = true;
        workspace.code_agents = vec![AgentInfo {
            agent: SessionAgent::Codex,
            path: Some("/fixture/codex".into()),
            version: None,
            problem: None,
            models: Some(vec![Model {
                id: "gpt-test".into(),
                name: "Fixture Codex".into(),
                synthetic_default: false,
                resolved_id: None,
                fast: false,
                efforts: vec![Effort::High],
            }]),
        }];
        workspace.projects = vec![CodeProject {
            id: project,
            name: "Picker project".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: Vec::new(),
            sessions: Vec::new(),
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
        workspace.view = View::NewCode;
        workspace
    });
    let builtin_rows = workspace.update(cx, |workspace, cx| {
        let list = workspace.launch_list(cx);
        assert!(list.profiles.is_empty());
        assert!(list.panel.rows.iter().any(|row| row.agent == SessionAgent::Codex));
        workspace.runner = Some(runner.clone());
        workspace.poll_custom_sidebar(false, cx);
        list.panel.rows
    });
    wait_for_view(cx, &workspace, |workspace| {
        workspace.code_form.profile_picker.reading.is_none() && workspace.code_list.loaded
    })
    .await;
    workspace.update_in(cx, |workspace, window, cx| {
        let list = workspace.launch_list(cx);
        assert_eq!(list.panel.rows, builtin_rows);
        assert_eq!(
            list.profiles.iter().map(|row| row.label.as_str()).collect::<Vec<_>>(),
            ["Fixture Peer"]
        );
        assert!((0..list.items_len()).any(|ix| list.items.item(ix) == Some(PanelItem::Profile(0))));
        let pinned = list.panel.rows[0].clone();
        assert!(workspace.code_form.toggle_favorite(&pinned));
        let first_profile = workspace.launch_list(cx).panel.rows.len();
        assert!(workspace.launch_list(cx).panel.calm);
        workspace
            .composer
            .edit(cx, |composer, _| composer.picker.cursor = first_profile);
        assert!(!workspace.cursor_on_all_models(cx));
        workspace
            .composer
            .edit(cx, |composer, _| composer.picker.cursor = first_profile + 1);
        assert!(workspace.cursor_on_all_models(cx));
        assert!(workspace.code_form.toggle_favorite(&pinned));
        workspace.open_overlay(Overlay::LaunchMenu(LaunchMenu::Model));
        workspace.run_panel_event(PanelEvent::Click(list.panel.rows.len()), window, cx);
        assert_eq!(
            crate::workspace::acp_picker::selected_profile(workspace, cx).map(|row| row.id),
            Some(profile)
        );
        let options = crate::workspace::acp_picker::composer_launch_options(workspace, cx);
        assert!(!options.model && !options.effort && !options.mode && !options.workspace);
    });
    type_and_send(&workspace, cx, "session-id", false);
    wait_for_view(cx, &workspace, |workspace| matches!(workspace.view, View::Code(_))).await;
    let (draft, id) = runtime().block_on(async {
        tokio::time::timeout(WAIT, async {
            loop {
                match events.next().await.unwrap() {
                    CodeEvent::Created { draft, id } => break (draft, id),
                    CodeEvent::StartFailed { error, .. } => panic!("composer start failed: {error}"),
                    _ => {}
                }
            }
        })
        .await
        .expect("the composer started its chosen peer")
    });
    wait_for_events(&runner, &id, |events| {
        events
            .iter()
            .any(|event| matches!(&event.event, WbEvent::Text { text, .. } if text == &id))
            .then_some(())
    });
    let session = runtime().block_on(runner.local_sessions().resolve(&id)).unwrap();
    workspace.update(cx, |workspace, cx| {
        workspace.projects[0].sessions.push(CodeSession::of(session.summary));
        assert!(workspace.pending_created(&draft, &id, cx));
        workspace.read_code_transcript(cx);
    });
    wait_for_view(cx, &workspace, |workspace| {
        matches!(&workspace.view, View::Code(view)
        if view.blocks.iter().any(|block| matches!(block, Block::Text(text) if text == &id)))
    })
    .await;
    workspace.update(cx, |workspace, _| assert!(!workspace.code_can_steer()));

    for decision in [Decision::Allow, Decision::Deny] {
        type_and_send(&workspace, cx, "ask", decision == Decision::Deny);
        let request = wait_for_events(&runner, &id, |events| {
            let blocks = crate::code::blocks(events.iter().map(|row| (row.seq, row.event.clone())));
            let Block::Approval { request_id, .. } = crate::code::pending_approval(&blocks)? else {
                return None;
            };
            Some(request_id.clone())
        });
        workspace.update(cx, |workspace, cx| workspace.read_code_transcript(cx));
        wait_for_view(cx, &workspace, |workspace| {
            matches!(&workspace.view, View::Code(view)
            if view.dock.permissions.current(&view.blocks).is_some())
        })
        .await;
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_permission_group(true, true, window, cx);
        });
        draw(cx);
        let action = if decision == Decision::Allow { "allow" } else { "deny" };
        let selector = Box::leak(format!("permission-{action}-{request}").into_boxed_str());
        let button = cx.debug_bounds(selector).expect("approval action is visible");
        let always = Box::leak(format!("permission-always-{request}").into_boxed_str());
        assert!(cx.debug_bounds(always).is_none());
        // A press on a card counts once it has been up a moment.
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.simulate_click(button.center(), Modifiers::none());
        wait_for_events(&runner, &id, |events| {
            events
                .iter()
                .any(|event| {
                    matches!(&event.event, WbEvent::ApprovalResolved { request_id, decision: actual, .. }
                if request_id == &request && *actual == decision)
                })
                .then_some(())
        });
        workspace.update(cx, |workspace, cx| workspace.read_code_transcript(cx));
        wait_for_view(cx, &workspace, |workspace| matches!(&workspace.view, View::Code(view)
            if view.blocks.iter().any(|block| matches!(block, Block::Approval { request_id, answer: Some(_), .. } if request_id == &request)))).await;
        draw(cx);
        assert!(cx.debug_bounds(selector).is_none());
    }

    runtime().block_on(PickerFixture::revoke(&runner, profile));
    workspace.update(cx, |workspace, cx| {
        workspace.view = View::NewCode;
        assert_eq!(
            crate::workspace::acp_picker::selected_profile(workspace, cx).map(|row| row.id),
            Some(profile)
        );
    });
    type_and_send(&workspace, cx, "Keep this draft", false);
    wait_for_view(cx, &workspace, |workspace| {
        workspace.code_form.profile_picker.validating.is_none()
    })
    .await;
    workspace.update(cx, |workspace, cx| {
        assert!(crate::workspace::acp_picker::selected_profile(workspace, cx).is_none());
        assert_eq!(workspace.launch_list(cx).panel.rows, builtin_rows);
        assert_eq!(workspace.code_form.agent, SessionAgent::Codex);
        assert!(matches!(workspace.view, View::NewCode));
        assert_eq!(workspace.composer.text.read(cx).value(), "Keep this draft");
        assert_eq!(
            workspace.composer.state(cx).note.as_deref(),
            Some(nexus_workbench::local_acp::PROFILE_APPROVAL_REQUIRED)
        );
    });
}
