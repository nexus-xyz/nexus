//! The top bar's pill goes when the agent stops, not at the next slow read of the crew.

use std::sync::Mutex;

use core::prelude::v1::test;
use gpui_kit::TestAppContext;

use super::*;
use crate::code::{CodeProject, CodeSession};
use crate::workspace::machine_source::MachineSource;
use crate::workspace::runs::Runs;
use nexus_workbench::event::TaskStatus;

const ID: &str = "stopped-agent";

/// The session at rest: its agent runs and left `background` commands, or it stopped.
fn summary(background: Option<usize>) -> Value {
    json!({
        "id": ID, "projectId": "p", "title": "Fix the build", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
        "capabilities": background.map(|_| json!({"compact": true})),
        "backgroundTotal": background.unwrap_or(0),
    })
}

fn event(seq: i64, event: WbEvent) -> Value {
    serde_json::to_value(StoredEvent {
        thread_id: ID.into(),
        seq,
        at: seq,
        event,
    })
    .unwrap()
}

fn task(status: TaskStatus) -> WbEvent {
    WbEvent::Task {
        task_id: "b1".into(),
        tool_use_id: Some("call".into()),
        task_type: Some("local_bash".into()),
        agent_type: None,
        status,
        description: "Run the site".into(),
        tool_count: None,
        total_tokens: None,
        duration_ms: None,
        detail: None,
    }
}

/// A command that goes on in the background.
fn started() -> Vec<Value> {
    let input = json!({"command": "npm test", "run_in_background": true});
    let call = WbEvent::Tool {
        id: "call".into(),
        name: "Bash".into(),
        input,
        parent: None,
    };
    vec![event(1, call), event(2, task(TaskStatus::Running))]
}

/// The app lists the session as `background` says, as it does on the session's push.
fn list(workspace: &mut Workspace, background: Option<usize>) {
    let session = CodeSession::of(serde_json::from_value(summary(background)).unwrap());
    workspace.projects = vec![CodeProject {
        id: "p".into(),
        name: "Website".into(),
        branch: Some("main".into()),
        pinned: false,
        remotes: vec![],
        machine: None,
        added_at: 0,
        sessions: vec![session],
        empty_workspace: false,
    }];
}

#[gpui_kit::test]
fn the_pill_goes_when_the_agent_stops_and_a_quiet_session_is_not_read_again(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let log = Arc::new(Mutex::new(started()));
    let reads = Arc::new(Mutex::new(0));
    let (host_log, host_reads) = (log.clone(), reads.clone());
    let host = Runs::deferred(
        "stopped-host",
        Arc::new(move |name: &'static str, args: Value| {
            let (send, read) = futures::channel::oneshot::channel();
            let answer = match name {
                "wb_thread_events" => {
                    *host_reads.lock().unwrap() += 1;
                    let after = args["afterSeq"].as_i64().unwrap_or(0);
                    let log = host_log.lock().unwrap();
                    log.iter()
                        .filter(|event| event["seq"].as_i64() > Some(after))
                        .cloned()
                        .collect()
                }
                "wb_threads" => json!([summary(None)]),
                _ => Value::Null,
            };
            let _ = send.send(Ok(answer));
            read
        }),
    );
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
        workspace.code_state.run_fixtures.insert(ID.into(), host);
        list(&mut workspace, Some(1));
        workspace.view = View::Code(crate::workspace::code_view::new_code_view(ID.into(), window, cx));
        workspace.side.fixture_session(ID);
        workspace
    });
    let sync = |cx: &mut gpui_kit::VisualTestContext| {
        workspace.update_in(cx, |workspace, _, cx| workspace.sync_agents_tool(cx));
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, _| workspace.crew_pill_words().map(|(words, _)| words))
    };
    assert_eq!(sync(cx).as_deref(), Some("1 command running"));
    let quiet = *reads.lock().unwrap();
    sync(cx);
    assert_eq!(
        *reads.lock().unwrap(),
        quiet,
        "nothing changed: no read until the slow one"
    );

    // The agent stopped, and its command with it.
    log.lock().unwrap().push(event(3, task(TaskStatus::Stopped)));
    workspace.update_in(cx, |workspace, _, _| list(workspace, None));
    assert_eq!(sync(cx), None);
}
