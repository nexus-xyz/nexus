//! "Restart agent" after "Allow subsessions" goes on, through the drawn menu. Headless: no credentials or agents.

use std::sync::{Arc, Mutex};

use core::prelude::v1::test;
use gpui_kit::{Entity, Modifiers, Task, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::*;
use crate::code::CodeProject;
use crate::workspace::View;
use crate::workspace::overlay::Overlay;
use crate::workspace::runs::Runs;
use crate::workspace::session_menu::{MenuPage, SessionMenu};

type Calls = Arc<Mutex<Vec<(&'static str, Value)>>>;

fn session(status: &str) -> CodeSession {
    CodeSession::of(
        serde_json::from_value(json!({
            "id": "a", "projectId": "p", "title": "Fix the build", "agent": "claude", "model": null,
            "permissionMode": "default", "via": "nexus", "status": status, "costUsd": 0.0, "nexusSessions": [],
            "contextTokens": null, "contextWindow": null, "createdAt": 0, "updatedAt": 1, "archived": false,
        }))
        .unwrap(),
    )
}

/// The restart page open on a session with `status`, and what its host is asked.
fn page<'a>(status: &str, cx: &'a mut TestAppContext) -> (Entity<Workspace>, Calls, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| cx.set_reduce_motion(true));
    let gateway = crate::gateway::Gateway::for_view_test(crate::code_run::runtime());
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let asked = Calls::default();
    let calls = asked.clone();
    let host = Runs::deferred(
        "restart-host",
        Arc::new(move |name: &'static str, args: Value| {
            let (send, read) = futures::channel::oneshot::channel();
            if name == "wb_stop" {
                calls.lock().unwrap().push((name, args));
            }
            let _ = send.send(Ok(Value::Null));
            read
        }),
    );
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let source = crate::workspace::machine_source::MachineSource::isolated();
        let mut workspace =
            Workspace::with_machine_source(Arc::new(gateway), events, arrivals, false, source, window, cx);
        workspace._code_poll = Task::ready(());
        workspace.auth = crate::workspace::Auth::SignedIn;
        workspace.view = View::Chat;
        workspace.code_state.run_fixtures.insert("a".into(), host);
        workspace.projects = vec![CodeProject {
            id: "p".into(),
            name: "Gateway".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: vec![],
            machine: None,
            added_at: 0,
            sessions: vec![session(status)],
            empty_workspace: false,
        }];
        workspace.open_overlay(Overlay::SessionMenu(SessionMenu {
            id: "a".into(),
            page: MenuPage::RestartOrchestration,
            in_title: false,
        }));
        workspace
    });
    cx.run_until_parked();
    (workspace, asked, cx)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx.debug_bounds(selector).expect("the row is drawn").center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn between_turns_the_agent_restarts_and_its_subsessions_are_not_halted(cx: &mut TestAppContext) {
    let (workspace, asked, cx) = page("idle", cx);
    click(cx, "session-restart-agent-a");
    let restart = ("wb_stop", json!({ "threadId": "a", "restart": true }));
    assert_eq!(*asked.lock().unwrap(), [restart]);
    workspace.read_with(cx, |workspace, _| assert!(workspace.overlay.session_menu().is_none()));
}

#[gpui_kit::test]
fn a_turn_that_runs_or_waits_for_the_person_is_never_cut(cx: &mut TestAppContext) {
    let (workspace, asked, cx) = page("running", cx);
    assert!(cx.debug_bounds("session-restart-agent-a").is_none());

    // The turn waits for an approval: also not offered. Asked all the same (a click on an older frame), nothing stops.
    workspace.update(cx, |workspace, cx| {
        workspace.projects[0].sessions[0].status = Status::NeedsYou;
        workspace.restart_for_subsessions("a", cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("session-restart-agent-a").is_none());
    assert!(asked.lock().unwrap().is_empty());

    click(cx, "session-restart-later-a");
    workspace.read_with(cx, |workspace, _| assert!(workspace.overlay.session_menu().is_none()));
}
