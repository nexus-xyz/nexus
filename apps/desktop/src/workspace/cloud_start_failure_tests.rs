//! Cloud start recovery in a real workspace window with isolated machines.
use crate::attachments::Attachment;
use crate::cloud::{
    CloudStart, project_start,
    waiting::{Message, Waiting},
};
use crate::code_run::CodeEvent;
use crate::workspace::cloud_starts::Starting;
use crate::workspace::{Auth, View, Workspace, code_start_tests::starting};
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};

const RAW: &str = "Sign in to Nexus to start synthetic PRIVATE_DETAIL";

fn file(id: u64) -> Attachment {
    Attachment {
        id,
        name: format!("{id}.txt"),
        bytes: std::sync::Arc::new(vec![1]),
        media_type: None,
        thumbnail: None,
        artifact: None,
    }
}

pub(in crate::workspace) fn pending(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext, String) {
    let (workspace, cx, draft) = starting(cx);
    workspace.update(cx, |workspace, cx| {
        workspace.auth = Auth::SignedIn;
        workspace.cloud_ui.on = true;
        cx.set_reduce_motion(true);
        let View::Code(view) = &mut workspace.view else {
            unreachable!()
        };
        let pending = view.pending.as_mut().unwrap();
        pending.new.attachments.files.push(file(1));
        pending.new.attachments.upload = Some(Default::default());
        let start = CloudStart {
            request_id: "req-1".into(),
            repo: "acme/web".into(),
            new: pending.new.clone(),
            waiting: Waiting::default(),
            run: project_start::ProjectRun::repo("acme/web"),
            memory: None,
            account: None,
        };
        let mut message = Message {
            text: "Check the tests".into(),
            ..Default::default()
        };
        message.attachments.files.push(file(2));
        start.waiting.push(message);
        pending.cloud = Some(start.clone());
        workspace.code_form.starting = None;
        workspace.cloud_ui.starts.add(Starting {
            draft: draft.clone(),
            start,
            home: None,
            since: std::time::Instant::now(),
            failed: None,
        });
    });
    (workspace, cx, draft)
}

fn fail(workspace: &Entity<Workspace>, draft: String, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.on_code_events(
            vec![CodeEvent::StartFailed {
                draft,
                error: RAW.into(),
            }],
            window,
            cx,
        );
    });
}

#[gpui_kit::test]
fn a_failed_start_wraps_its_full_safe_reason_and_keeps_its_actions_visible(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("pending-sends-when-ready").is_some());
    fail(&workspace, draft, cx);
    let heights = [560., 1400.].map(|width| {
        cx.simulate_resize(size(px(width), px(760.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let notice = cx.debug_bounds("cloud-start-failure-notice").unwrap();
        let text = cx.debug_bounds("cloud-start-failure-text").unwrap();
        let actions = cx.debug_bounds("cloud-start-failure-actions").unwrap();
        assert!(cx.debug_bounds("pending-sends-when-ready").is_none());
        assert!(cx.debug_bounds("start-end").is_none());
        for bounds in [
            text,
            actions,
            cx.debug_bounds("cloud-start-failure-icon").unwrap(),
            cx.debug_bounds("start-retry").unwrap(),
            cx.debug_bounds("start-edit").unwrap(),
        ] {
            assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
            assert!(bounds.left() >= notice.left() && bounds.right() <= notice.right() + px(1.));
            assert!(bounds.top() >= notice.top() && bounds.bottom() <= notice.bottom() + px(1.));
        }
        assert!(text.right() <= actions.left() || text.bottom() <= actions.top());
        // The icon centers on the reason's first line, at every width.
        let icon = cx.debug_bounds("cloud-start-failure-icon").unwrap();
        let first_line = text.top() + px(super::FAILURE_LINE / 2.);
        let icon_middle = icon.top() + icon.size.height / 2.;
        assert!((icon_middle - first_line).abs() <= px(0.5), "{icon:?} {text:?}");
        text.size.height
    });
    assert!(heights[0] > heights[1] && heights[1] > px(0.), "{heights:?}");
}

#[gpui_kit::test]
fn a_start_failed_event_keeps_the_retry_content_and_hides_raw_text(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    fail(&workspace, draft, cx);
    workspace.update_in(cx, |workspace, window, cx| {
        // With no runtime, a retry must not clear the failure and leave the session busy.
        workspace.retry_pending(window, cx);
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        let pending = view.pending.as_ref().unwrap();
        let failed = pending.failed.as_deref().unwrap();
        assert!(!failed.contains("PRIVATE_DETAIL"));
        assert!(!crate::setup::state::waiting(
            &super::super::nexus_sign_in::START_KEY.into(),
            cx
        ));
        let held = pending.cloud.as_ref().unwrap();
        assert_eq!(held.request_id, "req-1");
        assert_eq!(held.waiting.texts().len(), 1);
        assert_eq!(held.new.attachments.files.len(), 1);
        assert_eq!(
            crate::cloud::words::start_failure(held, project_start::NOT_STARTED),
            project_start::NOT_STARTED
        );
        assert!(
            !crate::cloud::words::start_failure(held, &format!("The session ended before it started: {RAW}"))
                .contains(RAW)
        );
        workspace.edit_pending(window, cx);
        assert!(matches!(workspace.view, View::NewCode));
        assert_eq!(
            workspace.composer.text.read(cx).value().as_ref(),
            "Fix the login\n\nCheck the tests"
        );
        assert_eq!(workspace.draft.files.len(), 2);
        assert!(workspace.draft.upload.is_none());
    });
}

/// A failed project start, taken back to New session before the Gateway projects are read (just after a restart),
/// still starts from its project when it is sent again (#2820). Before, it went as a start from its repository alone,
/// and its machine had no project.
#[gpui_kit::test]
fn a_project_start_sent_again_after_a_restart_keeps_its_project(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    workspace.update(cx, |workspace, _| {
        let View::Code(view) = &mut workspace.view else {
            unreachable!()
        };
        let start = view
            .pending
            .as_mut()
            .and_then(|pending| pending.cloud.as_mut())
            .unwrap();
        start.run = project_start::ProjectRun::new("prj_abcdefabcdef");
        start.repo = "https://github.com/acme/web".into();
    });
    fail(&workspace, draft, cx);
    workspace.update_in(cx, |workspace, window, cx| {
        // The window lists no Gateway project, as before the first read after a restart.
        workspace.edit_pending(window, cx);
        assert!(matches!(workspace.view, View::NewCode));
        let project = workspace.project_start(cx).map(|project| project.id);
        assert_eq!(
            project.as_deref(),
            Some("prj_abcdefabcdef"),
            "sent again, it names its project"
        );
    });
}

#[test]
fn only_a_finished_start_can_edit_after_its_machine_disappears() {
    use crate::cloud::CloudState::{Failed, Gone};
    assert!(
        super::use_machine_actions(Gone, false),
        "a live session or a start still waiting for its reply"
    );
    assert!(
        !super::use_machine_actions(Gone, true),
        "Edit recovers the failed draft"
    );
    assert!(
        super::use_machine_actions(Failed, true),
        "End still checks for unpushed work"
    );
}

#[test]
fn only_the_github_setup_refusals_offer_the_link() {
    for code in [
        "github_connection_required",
        "connection_required",
        "connection_expired",
    ] {
        assert!(super::github_setup_refusal(
            crate::cloud::words::refusal(0, code).unwrap()
        ));
    }
    assert!(!super::github_setup_refusal("Connect GitHub"));
    assert!(!super::github_setup_refusal(
        crate::cloud::words::refusal(0, "repo_setup_unavailable").unwrap()
    ));
}

#[gpui_kit::test]
fn a_hidden_github_refusal_restores_the_setup_action(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.set_view(View::Inbox, cx);
        let start = workspace.cloud_ui.starts.take(&draft).map(|one| one.start);
        let line = crate::cloud::words::refusal(0, "connection_expired").unwrap();
        workspace.project_start_refused(&draft, start, line.into(), window, cx);
        workspace.open_new_code(window, cx);
        workspace.sync_draft(window, cx);
        assert!(!workspace.cloud_ui.on, "the refusal returns the draft to this computer");
        assert_eq!(
            workspace.composer.text.read(cx).value().as_ref(),
            "Fix the login\n\nCheck the tests"
        );
        assert_eq!(workspace.draft.files.len(), 2);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("composer-connect-github").is_some());
}

/// Gateway's note on a start that goes on shows under its step while it starts, and once as a notice when the session
/// is made, since the start's row goes then.
#[gpui_kit::test]
fn gateways_start_note_shows_on_the_row_and_once_the_session_is_made(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    let note = "The machine's own Nexus runs this session.";
    let start = workspace.read_with(cx, |workspace, _| workspace.starting_cloud().unwrap().clone());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("cloud-start-note").is_none(), "no note, no line");
    start.run.noted(note);
    workspace.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("cloud-start-note").is_some(), "the note under the step");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.on_code_events(
            vec![CodeEvent::Created {
                draft,
                id: "t_made".into(),
            }],
            window,
            cx,
        );
        let shown = workspace
            .notices
            .read(cx)
            .current()
            .map(|notice| notice.text.to_string());
        assert_eq!(shown.as_deref(), Some(note));
    });
}

/// Gateway's deadline ended the session: Start again uses a new machine, so it asks first, as for a start whose machine
/// is gone.
#[gpui_kit::test]
fn a_start_gateway_ended_at_its_deadline_asks_before_it_uses_a_new_machine(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    let reason = "The session did not start within 30 minutes: the machine was still queued.";
    workspace.update_in(cx, |workspace, window, cx| {
        let start = workspace.starting_cloud().unwrap().clone();
        start.run.ended_at_deadline(reason);
        workspace.on_code_events(
            vec![CodeEvent::StartFailed {
                draft,
                error: reason.into(),
            }],
            window,
            cx,
        );
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let again = cx.debug_bounds("start-retry").expect("Start again");
    assert!(cx.debug_bounds("start-again-question").is_none());
    cx.simulate_click(again.center(), gpui_kit::Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("start-again-question").is_some(), "it asks first");
}

/// A Codex start on the person's plan shows its sign-in code, then Gateway ends it at its deadline: the card and its
/// actions go, and the failure line shows Gateway's reason (#2513).
#[gpui_kit::test]
fn a_codex_start_gateway_ended_drops_its_sign_in_card(cx: &mut TestAppContext) {
    use nexus_workbench::event::{SessionAgent, Via};
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    let reason = "The session did not start within 30 minutes: Codex was still signing in.";
    workspace.update(cx, |workspace, _| {
        let View::Code(view) = &mut workspace.view else {
            unreachable!()
        };
        let start = view
            .pending
            .as_mut()
            .and_then(|pending| pending.cloud.as_mut())
            .unwrap();
        start.new.agent = SessionAgent::Codex;
        start.new.via = Via::Subscription;
        start.run.on_machine("cm_codex");
    });
    let code = serde_json::json!({"machine": "cm_codex", "state": "code", "code": "K7QF-29XD",
        "link": "https://auth.openai.com/codex/device", "expiresAt": 900_000});
    crate::machines::get().cloud_event(nexus_cloud::desktop::codex_sign_in::EVENT, &code, &Default::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds("codex-sign-in-card").is_some(),
        "the code shows while the start goes on"
    );

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.starting_cloud().unwrap().run.ended_at_deadline(reason);
        workspace.on_code_events(
            vec![CodeEvent::StartFailed {
                draft,
                error: reason.into(),
            }],
            window,
            cx,
        );
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    for gone in ["codex-sign-in-card", "codex-team-api", "codex-open-again"] {
        assert!(cx.debug_bounds(gone).is_none(), "{gone} stays after the start failed");
    }
    assert!(cx.debug_bounds("start-retry").is_some(), "the failure line shows");
}

/// Gateway refuses the start while its own view is open: New session comes back with the message, and the composer
/// says why, frame after frame (#2260). With no copy here, it does not say the message runs here.
#[gpui_kit::test]
fn a_refused_start_says_why_and_where_its_message_goes(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    let line = crate::cloud::words::refusal(0, "repo_setup_unavailable").unwrap();
    workspace.read_with(cx, |workspace, _| {
        let start = workspace.starting_cloud().unwrap().clone();
        let _ = start.run.refused_with(line);
    });
    fail(&workspace, draft, cx);
    for _ in 0..3 {
        workspace.update_in(cx, |workspace, window, cx| workspace.sync_draft(window, cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    workspace.read_with(cx, |workspace, cx| {
        assert!(matches!(workspace.view, View::NewCode));
        assert!(!workspace.cloud_ui.on, "this computer");
        assert!(
            workspace.composer.text.read(cx).value().contains("Fix the login"),
            "the message is kept"
        );
        // No copy of the repository here: the missing-folder dialog asks where the message goes, and the note says
        // why without claiming it runs here (D238).
        assert!(workspace.cloud_ui.missing.is_some(), "the dialog asks where it goes");
        let note = workspace.composer.state(cx).note.clone().map(|note| note.to_string());
        assert_eq!(note.as_deref(), Some(line), "the composer says why");
    });
    assert!(cx.debug_bounds("composer-note-line").is_some(), "the note is drawn");
}

/// Another command fails in the same batch as the refusal: its error is a notice, and the refusal's note stays after a
/// passing note would have gone (#2260).
#[gpui_kit::test]
fn another_failure_beside_a_refusal_keeps_the_refusals_note(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    let line = crate::cloud::words::refusal(0, "repo_setup_unavailable").unwrap();
    workspace.update_in(cx, |workspace, window, cx| {
        let start = workspace.starting_cloud().unwrap().clone();
        let _ = start.run.refused_with(line);
        workspace.on_code_events(
            vec![
                CodeEvent::StartFailed {
                    draft,
                    error: RAW.into(),
                },
                CodeEvent::Failed("Could not rename the session.".into()),
            ],
            window,
            cx,
        );
    });
    workspace.read_with(cx, |workspace, cx| {
        let notice = workspace.notices.read(cx).current().map(|notice| notice.text.clone());
        assert_eq!(notice.as_deref(), Some("Could not rename the session."));
    });
    cx.executor()
        .advance_clock(nexus_desktop_composer::PASSING_NOTE_FOR * 2);
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let note = workspace.composer.state(cx).note.clone().map(|note| note.to_string());
        let note = note.expect("the refusal's note stays");
        assert!(note.contains(line), "{note}");
    });
}

/// The person left for another page before Gateway refused: the note that says where the messages went stays when
/// another command fails in the same batch, and that failure is a notice.
#[gpui_kit::test]
fn another_failure_beside_a_refusal_seen_elsewhere_keeps_where_the_messages_went(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    let line = crate::cloud::words::refusal(0, "repo_setup_unavailable").unwrap();
    workspace.update_in(cx, |workspace, window, cx| {
        let start = workspace.starting_cloud().unwrap().clone();
        let _ = start.run.refused_with(line);
        workspace.view = View::Page(crate::pages::PageId::Usage);
        workspace.on_code_events(
            vec![
                CodeEvent::StartFailed {
                    draft,
                    error: RAW.into(),
                },
                CodeEvent::Failed("Could not rename the session.".into()),
            ],
            window,
            cx,
        );
    });
    workspace.read_with(cx, |workspace, cx| {
        let notice = workspace.notices.read(cx).current().map(|notice| notice.text.clone());
        assert_eq!(notice.as_deref(), Some("Could not rename the session."));
    });
    cx.executor()
        .advance_clock(nexus_desktop_composer::PASSING_NOTE_FOR * 2);
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| {
        let note = workspace.composer.state(cx).note.clone().map(|note| note.to_string());
        let note = note.expect("the note says where the messages went");
        assert!(note.contains("Your messages are in New session."), "{note}");
    });
}

#[gpui_kit::test]
fn a_hidden_start_keeps_its_reply_and_queued_messages(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_new_code(window, cx);
        assert!(workspace.cloud_ui.starts.going(&draft));
        workspace
            .composer
            .text
            .update(cx, |state, cx| state.set_value("Typed later", window, cx));
        workspace.draft.files.push(file(3));
    });
    fail(&workspace, draft.clone(), cx);
    workspace.update_in(cx, |workspace, window, cx| {
        assert_eq!(
            workspace.composer.text.read(cx).value().as_ref(),
            "Typed later",
            "its messages do not join what is typed for another session"
        );
        let notice = workspace.notices.read(cx).current().map(|notice| notice.text.clone());
        let notice = notice.expect("a notice says so");
        assert!(notice.contains("Fix the login"), "{notice}");
        assert!(!notice.contains("PRIVATE_DETAIL"), "{notice}");
        // Its row opens it, with its failure and its messages. Edit takes them all to New session.
        workspace.open_cloud_session(&draft, window, cx);
        let View::Code(view) = &workspace.view else {
            panic!("the failed session is open");
        };
        assert!(view.pending.as_ref().unwrap().failed.is_some());
        workspace.edit_pending(window, cx);
        assert_eq!(workspace.cloud_ui.starts.iter().count(), 0);
        assert_eq!(
            workspace.composer.text.read(cx).value().as_ref(),
            "Typed later\n\nFix the login\n\nCheck the tests"
        );
        assert_eq!(workspace.draft.files.len(), 3);
    });
}

#[gpui_kit::test]
fn a_start_names_its_step_folds_the_finished_ones_and_keeps_to_the_column(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, _) = pending(cx);
    let start = workspace.read_with(cx, |workspace, _| workspace.starting_cloud().unwrap().clone());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds("cloud-start-done").is_none(),
        "a host that reports no steps"
    );
    assert_eq!(
        super::sends_when_ready(Some(&start)),
        "Sends when the machine is ready",
        "no typical time before three starts"
    );

    start.run.at_step(
        &[230, 250, 900],
        &serde_json::json!({ "start": { "version": 1, "now": 90_000, "steps": [
            { "id": "code", "label": "getting_code", "startedAt": 0, "finishedAt": 86_000 },
            { "id": "setup", "label": "running_setup", "startedAt": 86_000, "finishedAt": null }
        ] } }),
    );
    assert_eq!(
        super::sends_when_ready(Some(&start)),
        "Sends when the machine is ready · usually about 4 min"
    );
    for width in [560., 1400.] {
        cx.simulate_resize(size(px(width), px(760.)));
        workspace.update(cx, |_, cx| cx.notify());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let step = cx.debug_bounds("cloud-start-step").unwrap();
        let done = cx.debug_bounds("cloud-start-done").unwrap();
        let next = cx.debug_bounds("cloud-start-next").unwrap();
        assert!(done.top() >= step.bottom(), "under the running step");
        assert!(
            next.top() > done.top(),
            "the waiting step comes after the finished ones"
        );
        assert!(done.right() <= px(width) && step.right() <= done.right());
    }
}
