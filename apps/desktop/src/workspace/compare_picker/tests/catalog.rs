use super::*;
use core::prelude::v1::test;

#[gpui_kit::test]
fn partial_discovery_preserves_valid_counts_and_drops_invalid_models(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx);
    workspace.update_in(cx, |ws, window, cx| {
        ws.projects = vec![crate::code::CodeProject {
            id: "local-project".into(),
            name: "Local".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![code_session("t_claude", "claude")],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
        ws.view = View::Code(crate::workspace::code_view::new_code_view(
            "t_claude".into(),
            window,
            cx,
        ));
        ws.code_agents = vec![
            agent_info(SessionAgent::Claude, true, &["auto", "sonnet"]),
            agent_info(SessionAgent::Codex, false, &[]),
        ];
        ws.open_compare_picker("t_claude".into(), "Compare approaches".into(), true, cx);
        let state = ws.overlay.compare_picker().expect("picker");
        assert!(!state.rows.iter().any(|r| r.model.as_deref() == Some("auto")));
        let ix = state
            .rows
            .iter()
            .position(|r| r.model.as_deref() == Some("sonnet"))
            .expect("model");
        ws.step_compare_picker(ix, 1, cx);
        ws.step_compare_picker(ix, 1, cx);
        ws.code_agents[1] = agent_info(SessionAgent::Codex, true, &["gpt-5"]);
        ws.refresh_compare_picker_rows(cx);
        let state = ws.overlay.compare_picker().expect("picker");
        assert!(
            state
                .rows
                .iter()
                .any(|r| r.model.as_deref() == Some("gpt-5") && r.disabled_reason.is_none())
        );
        assert!(state.can_submit() && state.specs().iter().all(|spec| spec.model.as_deref() == Some("sonnet")));
        ws.code_agents[0] = agent_info(SessionAgent::Claude, false, &[]);
        ws.refresh_compare_picker_rows(cx);
        assert_eq!(ws.overlay.compare_picker().expect("picker").total(), 0);
    });
}

#[gpui_kit::test]
fn closed_menu_uses_child_routes_for_nexus_and_opencode(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx);
    workspace.update_in(cx, |ws, window, cx| {
        ws.projects = vec![crate::code::CodeProject {
            id: "local-project".into(),
            name: "Local".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![code_session("n", "nexus")],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
        ws.view = View::Code(crate::workspace::code_view::new_code_view("n".into(), window, cx));
        ws.code_agents = vec![
            agent_info(SessionAgent::Nexus, true, &[]),
            agent_info(SessionAgent::Opencode, true, &["only/on-plan"]),
        ];
        ws.models = vec![crate::model::ModelChoice {
            id: "openai/gpt-5".into(),
            name: "gpt-5".into(),
            maker: "openai".into(),
            usable: true,
            off: false,
            output_usd: None,
            hint: None,
        }];
        ws.code_form.local_subscription = true;
        assert!(ws.session_pick().is_none());
        let (rows, ready) = ws.compare_picker_rows(Via::Nexus, cx);
        assert!(ready);
        let offered = rows
            .iter()
            .filter(|r| r.agent == SessionAgent::Nexus || r.agent == SessionAgent::Opencode)
            .map(|r| (r.agent, r.model.clone(), r.payer.clone()))
            .collect::<Vec<_>>();
        assert!(
            offered
                .iter()
                .any(|(a, m, _)| *a == SessionAgent::Nexus && m.as_deref() == Some("openai/gpt-5")),
            "{offered:?}"
        );
        assert!(
            offered
                .iter()
                .any(|(a, m, _)| *a == SessionAgent::Opencode && m.as_deref() == Some("only/on-plan")),
            "{offered:?}"
        );
        assert!(
            !offered
                .iter()
                .any(|(a, m, _)| *a == SessionAgent::Opencode && m.as_deref() == Some("openai/gpt-5"))
        );
    });
}

#[test]
fn comparison_specs_omit_absent_options_and_refuse_auto_and_acp() {
    let mut picker = ComparePickerState::sample();
    picker.rows = vec![
        row(SessionAgent::Claude, None, None),
        row(SessionAgent::Codex, Some("gpt-5"), None),
        row(SessionAgent::Nexus, Some("nexus/auto"), None),
        row(SessionAgent::Acp, None, None),
    ];
    for ix in 0..4 {
        picker.increment(ix);
    }
    assert_eq!(picker.total(), 2);
    assert_eq!(
        serde_json::json!(picker.specs()),
        serde_json::json!([{"agent":"claude"},{"agent":"codex","model":"gpt-5"}])
    );
    picker.rows[2].count = 1;
    assert!(!picker.can_submit());
    assert_eq!(picker.specs().len(), 2);
}

#[test]
fn launch_replies_require_the_same_parent_and_request() {
    let mut first = ComparePickerState::sample();
    first.launching = true;
    assert!(first.matches_launch(&first.parent_id, &first.request_id));
    assert!(!first.matches_launch("other", &first.request_id));
    let mut replacement = ComparePickerState::sample();
    replacement.launching = true;
    assert!(!replacement.matches_launch(&first.parent_id, &first.request_id));
}

#[gpui_kit::test]
fn remote_catalog_recovers_in_the_same_picker_after_retry(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    workspace.update_in(cx, |ws, window, cx| {
        let mut parent = code_session("remote", "claude");
        parent.machine = Some("server".into());
        ws.projects = vec![crate::code::CodeProject {
            id: "local-project".into(),
            name: "Remote".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![parent],
            machine: Some("server".into()),
            added_at: 0,
            empty_workspace: false,
        }];
        ws.view = View::Code(crate::workspace::code_view::new_code_view("remote".into(), window, cx));
        ws.code_form.harness = Some(crate::workspace::harness::RemoteHarness {
            machine: "server".into(),
            agents: vec![],
            error: Some("offline".into()),
            checking: false,
            check_started: None,
        });
        ws.open_overlay(Overlay::ComparePicker(ComparePickerState::new(
            "remote".into(),
            "prompt".into(),
            true,
            vec![],
            false,
        )));
        ws.refresh_compare_picker_rows(cx);
        assert_eq!(
            ws.overlay.compare_picker().expect("picker").error.as_deref(),
            Some("offline")
        );
        ws.retry_compare_picker(cx);
        let snapshot = ws.code_form.harness.as_mut().expect("catalog");
        assert!(snapshot.checking);
        snapshot.checking = false;
        snapshot.check_started = None;
        snapshot.error = None;
        snapshot.agents = vec![agent_info(SessionAgent::Claude, true, &["sonnet"])];
        ws.refresh_compare_picker_rows(cx);
        let picker = ws.overlay.compare_picker().expect("picker");
        assert!(picker.ready && picker.error.is_none());
        assert!(picker.rows.iter().any(|r| r.model.as_deref() == Some("sonnet")));
    });
}

#[test]
fn effort_is_per_attempt_and_follows_the_model_through_discovery() {
    let mut state = ComparePickerState::sample();
    let mut model = row(SessionAgent::Codex, Some("gpt-5"), None);
    model.levels = vec![(Effort::Low, "Low"), (Effort::High, "High")];
    let other = row(SessionAgent::Claude, None, None);
    state.rows = vec![model.clone(), other.clone()];
    state.increment(0);
    state.increment(0);
    state.set_effort(0, 0, Some(Effort::Low));
    state.set_effort(0, 1, Some(Effort::High));
    state.apply_catalog(vec![other.clone(), model.clone()], true, None);
    let args = state.payload();
    assert_eq!(args["threadId"], "t_parent");
    assert!(args.get("newParent").is_none());
    assert_eq!(args["attempts"][0]["effort"], "low");
    assert_eq!(args["attempts"][1]["effort"], "high");
    state.decrement(1);
    state.increment(1);
    assert!(state.specs()[1].effort.is_none());
    model.levels.remove(0);
    state.apply_catalog(vec![model, other], true, None);
    state.set_effort(0, 1, Some(Effort::Low));
    assert!(state.specs().iter().all(|s| s.effort.is_none()));
    state.launching = true;
    state.set_effort(0, 0, Some(Effort::High));
    assert!(state.specs()[0].effort.is_none());
}

#[gpui_kit::test]
fn new_session_compares_in_the_selected_project_without_a_previous_message(cx: &mut TestAppContext) {
    use crate::workspace::runs::{Runs, Source};
    use nexus_workbench::event::PermissionMode;
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (ws, cx) = fixture(cx);
    let dir = tempfile::tempdir().unwrap();
    ws.update_in(cx, |ws, _, cx| {
        ws.view = View::NewCode;
        ws.projects = vec![crate::code::CodeProject {
            id: "project".into(),
            name: "Project".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: vec![],
            sessions: vec![],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
        ws.code_state.run_fixtures.insert(
            "project".into(),
            Runs::deferred_source(
                Source::Local {
                    data: dir.path().into(),
                    scope: "gw|org".into(),
                },
                Arc::new(|_, _| panic!("opening the picker must not dispatch any requests")),
            ),
        );
        ws.code_form.plain = false;
        ws.code_form.project = Some("project".into());
        ws.code_form.agent = SessionAgent::Codex;
        ws.code_form.mode = PermissionMode::Plan;
        assert!(!ws.compare_offered());
        ws.code_form.mode = PermissionMode::Default;
        ws.code_form.pick_plan(SessionAgent::Codex);
        let mut info = agent_info(SessionAgent::Codex, true, &["gpt-5"]);
        info.models.as_mut().unwrap()[0].efforts = vec![Effort::Low, Effort::High];
        ws.code_agents = vec![info];
        assert!(ws.compare_offered());
        ws.open_project_compare("First prompt".into(), cx);
        let state = ws.overlay.compare_picker_mut().expect("new session picker");
        let ix = state
            .rows
            .iter()
            .position(|r| r.model.as_deref() == Some("gpt-5"))
            .unwrap();
        state.increment(ix);
        state.increment(ix);
        state.set_effort(ix, 1, Some(Effort::High));
        assert!(state.can_submit());
        let args = state.payload();
        assert!(args.get("threadId").is_none());
        assert_eq!(args["newParent"]["projectId"], "project");
        assert_eq!(args["newParent"]["via"], "subscription");
        assert_eq!(args["prompt"], "First prompt");
        assert_eq!(args["attempts"][1]["effort"], "high");
        assert!(args["attempts"][0].get("effort").is_none());
        ws.close_compare_picker(cx);
        ws.code_form.review.on = true;
        assert!(!ws.compare_offered());
    });
}
