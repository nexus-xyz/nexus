//! The side pane's reads of a session while an installed agent is slow to list its models.

use std::sync::Arc;

use core::prelude::v1::test;
use gpui_kit::TestAppContext;

use super::*;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::runs::Runs;

const ID: &str = "slow-models";

/// The session's host. `wb_overview` also lists each agent's models, so it has no answer yet.
fn host() -> Runs {
    let calls = move |name: &'static str, _args: Value| {
        let (send, read) = futures::channel::oneshot::channel();
        let answer = match name {
            "wb_threads" => json!([{
                "id": ID, "projectId": "p", "title": "Fix the build", "agent": "claude", "model": null,
                "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0, "nexusSessions": [],
                "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
            }]),
            "wb_thread_events" => json!([]),
            "wb_thread_page" => json!({"events": []}),
            _ => {
                std::mem::forget(send);
                return read;
            }
        };
        let _ = send.send(Ok(answer));
        read
    };
    Runs::deferred("slow-models-host", Arc::new(calls))
}

#[gpui_kit::test]
fn overview_and_connection_do_not_wait_for_an_agents_models(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let source = MachineSource::isolated();
        let mut workspace =
            Workspace::with_machine_source(Arc::new(gateway), events, arrivals, false, source, window, cx);
        workspace._code_poll = Task::ready(());
        workspace.code = None;
        workspace.runner = None;
        workspace.auth = crate::workspace::Auth::SignedIn;
        workspace.code_state.run_fixtures.insert(ID.into(), host());
        workspace.view = View::Code(crate::workspace::code_view::new_code_view(ID.into(), window, cx));
        workspace.side.fixture_session(ID);
        workspace
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.sync_agents_tool(cx);
        workspace.show_connection(window, cx);
    });
    cx.run_until_parked();

    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.crew().is_some(), "Overview");
        let pane = workspace.side.connection.as_ref().expect("the pane");
        let title = pane.summary.as_ref().map(|summary| summary.title.as_str());
        assert_eq!((title, &pane.problem), (Some("Fix the build"), &None));
    });
}
