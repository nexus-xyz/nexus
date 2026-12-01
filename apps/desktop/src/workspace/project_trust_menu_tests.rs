use super::*;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::runs::{Runs, Source};
use crate::workspace::{Auth, View};
use core::prelude::v1::test;
use futures::channel::oneshot;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Rpc {
    calls: Arc<Mutex<Vec<(&'static str, serde_json::Value)>>>,
}

impl Rpc {
    fn runner(&self, trusted: Option<bool>, refuses_read: bool) -> Runs {
        let calls = self.calls.clone();
        Runs::deferred_source(
            Source::Local {
                data: "fixture-store".into(),
                scope: "fixture-org".into(),
            },
            Arc::new(move |name, args| {
                let response = match name {
                    "wb_project_claude_trust" if refuses_read => Err("Unknown command".into()),
                    "wb_project_claude_trust" => Ok(json!(ClaudeTrust {
                        trusted,
                        ..Default::default()
                    })),
                    "wb_project_claude_trust_set" => Ok(json!(ClaudeTrust {
                        trusted: args["trusted"].as_bool(),
                        ..Default::default()
                    })),
                    _ => panic!("Unexpected command {name}"),
                };
                calls.lock().unwrap().push((name, args));
                let (send, receive) = oneshot::channel();
                send.send(response).unwrap();
                receive
            }),
        )
    }

    fn take_calls(&self) -> Vec<(&'static str, serde_json::Value)> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}

fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    cx.update(gpui_kit::init);
    let (gateway, _gateway_events) = crate::gateway::Gateway::start();
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace.code = None;
        workspace.runner = None;
        workspace.auth = Auth::SignedIn;
        workspace.view = View::Chat;
        workspace.sidebar_open = true;
        workspace.onboarding.leave();
        workspace
    });
    cx.run_until_parked();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.projects = ["local", "remote"]
            .into_iter()
            .map(|id| CodeProject {
                id: id.into(),
                name: id.into(),
                branch: None,
                pinned: false,
                remotes: vec!["https://github.com/example/repository".into()],
                sessions: Vec::new(),
                machine: None,
                added_at: 0,
            })
            .collect();
        cx.notify();
    });
    (workspace, cx)
}

fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector)
}

#[cfg(debug_assertions)]
#[gpui_kit::test]
fn opening_and_clicking_applies_to_every_copy(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let rpc = Rpc::default();
    workspace.update_in(cx, |workspace, _, _| {
        workspace
            .run_fixtures
            .insert("local".into(), rpc.runner(Some(true), false));
        workspace.run_fixtures.insert("remote".into(), rpc.runner(None, false));
    });
    let project = drawn(cx, "project-local").expect("project head");
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: project.center(),
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    let trust = drawn(cx, "project-trust").expect("trust action");
    cx.simulate_mouse_move(trust.center(), None, Modifiers::none());
    let tip = drawn(cx, "project-trust-tip").expect("the hover popup");
    assert!(tip.top() >= trust.bottom());
    cx.simulate_mouse_move(project.center(), None, Modifiers::none());
    assert_eq!(drawn(cx, "project-trust-tip"), None);
    let focused = (0..32).any(|_| {
        cx.update(|window, cx| window.focus_next(cx));
        drawn(cx, "project-trust-tip").is_some()
    });
    assert!(focused, "the popup appears when Tab reaches the trust action");
    assert_eq!(
        rpc.take_calls(),
        ["local", "remote"].map(|id| ("wb_project_claude_trust", json!({ "projectId": id }))),
    );
    cx.simulate_click(trust.center(), Modifiers::none());
    assert_eq!(drawn(cx, "project-trust"), None);
    assert_eq!(
        rpc.take_calls(),
        ["local", "remote"].map(|id| (
            "wb_project_claude_trust_set",
            json!({ "projectId": id, "trusted": true })
        )),
    );
    workspace.update_in(cx, |workspace, _, cx| {
        for id in ["local", "remote"] {
            assert_eq!(workspace.claude_trust.read[id].trusted, Some(true));
            workspace.run_fixtures.insert(id.into(), rpc.runner(Some(true), false));
        }
        workspace.toggle_project_menu("local", cx);
    });
    let untrust = drawn(cx, "project-trust").expect("untrust action");
    assert_eq!(
        rpc.take_calls(),
        ["local", "remote"].map(|id| ("wb_project_claude_trust", json!({ "projectId": id }))),
    );
    cx.simulate_click(untrust.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        rpc.take_calls(),
        ["local", "remote"].map(|id| (
            "wb_project_claude_trust_set",
            json!({ "projectId": id, "trusted": false })
        )),
    );
    workspace.read_with(cx, |workspace, _| {
        for id in ["local", "remote"] {
            assert_eq!(workspace.claude_trust.read[id].trusted, Some(false));
        }
        assert!(workspace.overlay.project_menu().is_none());
    });
}

#[gpui_kit::test]
fn refused_reads_hide_the_row_even_with_cached_answers(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let rpc = Rpc::default();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.run_fixtures.insert("local".into(), rpc.runner(None, true));
        workspace
            .claude_trust
            .read
            .insert("local".into(), ClaudeTrust::default());
        workspace.toggle_project_menu("local", cx);
    });
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(trust_action(workspace.menu_trust_answers(&["local".into()])).is_none());
    });
    assert_eq!(
        rpc.take_calls(),
        [("wb_project_claude_trust", json!({ "projectId": "local" }))]
    );
}

#[cfg(debug_assertions)]
#[gpui_kit::test]
fn clicking_with_no_runner_sends_nothing(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let rpc = Rpc::default();
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.run_fixtures.insert("local".into(), rpc.runner(None, false));
        workspace.toggle_project_menu("local", cx);
    });
    let trust = drawn(cx, "project-trust").expect("trust action");
    assert_eq!(
        rpc.take_calls(),
        [("wb_project_claude_trust", json!({ "projectId": "local" }))]
    );
    workspace.update_in(cx, |workspace, _, _| workspace.run_fixtures.clear());
    cx.simulate_click(trust.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(rpc.take_calls().is_empty());
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.overlay.project_menu().is_none());
        assert!(workspace.composer_note.is_some());
    });
}

#[test]
fn the_label_reflects_the_answers() {
    let trusts = |trusted| ClaudeTrust {
        trusted,
        ..Default::default()
    };
    assert_eq!(
        trust_action([trusts(Some(true)), trusts(Some(true))].iter()),
        Some((false, "Untrust project"))
    );
    for answer in [None, Some(false)] {
        assert_eq!(trust_action([trusts(answer)].iter()), Some((true, "Trust project")));
        assert_eq!(
            trust_action([trusts(Some(true)), trusts(answer)].iter()),
            Some((true, "Trust project"))
        );
    }
    assert_eq!(trust_action(std::iter::empty()), None);
}

#[test]
fn the_popup_explains_settings_and_running_sessions() {
    let configured = ClaudeTrust {
        found: Found {
            hooks: 3,
            ..Default::default()
        },
        opencode: Found {
            mcp_servers: 1,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        trust_tip(true, true, [&configured].into_iter()),
        "Turns on 3 hooks, 1 MCP server. Running sessions use this after they restart. \
         Cross-project subsessions can start here right away.",
    );
    assert_eq!(
        trust_tip(true, false, [&ClaudeTrust::default()].into_iter()),
        "Cross-project subsessions can start here right away.",
    );
    assert_eq!(
        trust_tip(false, true, [&configured].into_iter()),
        "Running sessions keep the project's settings until they restart. New cross-project subsessions here are refused.",
    );
    assert_eq!(
        trust_tip(false, false, [&configured].into_iter()),
        "New cross-project subsessions here are refused.",
    );
}
