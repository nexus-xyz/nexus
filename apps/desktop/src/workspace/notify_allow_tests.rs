//! Headless: a notification's "Allow once" (`Workspace::allow_notified`) answers the session's request through a
//! fixture transport. No runner, no network.
use core::prelude::v1::test;
use std::sync::{Arc, Mutex};

use futures::channel::oneshot;
use gpui_kit::TestAppContext;
use serde_json::Value;

use crate::workspace::machine_source::MachineSource;
use crate::workspace::runs::{Runs, Source};
use crate::workspace::{Auth, Workspace};

#[gpui_kit::test]
fn allow_once_answers_the_request_where_the_session_runs(cx: &mut TestAppContext) {
    let calls: Arc<Mutex<Vec<(&'static str, Value)>>> = Arc::default();
    let seen = calls.clone();
    let runs = Runs::deferred_source(
        Source::Machine("box".into()),
        Arc::new(move |name, args| {
            seen.lock().unwrap().push((name, args));
            let (send, receive) = oneshot::channel();
            let _ = send.send(Ok(Value::Null));
            receive
        }),
    );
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
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.code = None;
        workspace.runner = None;
        workspace.auth = Auth::SignedIn;
        workspace.code_state.run_fixtures.insert("t-1".into(), runs);
        workspace
    });
    cx.run_until_parked();

    let allowed = workspace.read_with(cx, |workspace, _| workspace.allow_notified("t-1", "r-7"));
    assert!(allowed);
    cx.run_until_parked();
    let calls = calls.lock().unwrap();
    let (name, args) = calls.first().expect("the approval was sent");
    assert_eq!(*name, "wb_approve");
    assert_eq!(args["threadId"], "t-1");
    assert_eq!(args["requestId"], "r-7");
    assert_eq!(args["decision"], "allow");
    drop(calls);

    // A session this window has no commands for: the caller opens it instead.
    let other = workspace.read_with(cx, |workspace, _| workspace.allow_notified("t-unknown", "r-8"));
    assert!(!other);
}
