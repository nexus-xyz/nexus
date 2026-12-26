use nexus_protocol_client::Status;
use nexus_workbench::event::ThreadStatus;
use serde_json::json;

use super::super::core_calls::tests::{answer, next};
use super::super::core_log::tests::{connect, greeted, opened};
use super::super::tests::until;
use super::*;

fn row(listing: bool) -> Value {
    let mut row = json!({
        "id": "cs_1", "kind": "code", "title": "T", "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
        "where": {"kind": "cloud", "machine": "cm_1"}, "org": "org_1", "project": null, "agent": "claude", "model": null,
        "parent": null, "archived": false, "createdAt": "2026-12-21T06:30:00Z", "updatedAt": "2026-12-21T06:59:00Z",
    });
    if listing {
        row["listing"] = json!({"pinned": true, "settled": true});
        row["name"] = json!("login");
    }
    json!({"ok": {"row": row}})
}

/// The machine sleeps and no window shows the session: the server takes the change, and the list shows it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_is_pinned_and_settled_without_its_machine() {
    let machines = opened("place1");
    let (client, mut connections) = connect(&machines);
    let held = json!({
        "id": "t1", "projectId": "p1", "title": "T", "name": "t", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": ThreadStatus::Idle, "costUsd": 0.0,
        "nexusSessions": [], "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1,
        "archived": false,
    });
    let held = serde_json::from_value(held).expect("a session");
    machines.with_server("place1", |server| server.threads.insert("t1".into(), held));
    let mut side = greeted(&mut connections, &["sessions"]).await;
    until("the connection", || client.status() == Status::Up).await;

    for args in [
        json!({"threadId": "t1", "title": "New", "pinned": true}),
        json!({"threadId": "t1", "archived": true}),
        json!({"threadId": "t2", "pinned": true}),
    ] {
        let sent = machines.call_over_core("place1", "wb_thread_update", &args);
        assert!(sent.is_none(), "{args}");
    }
    let set = UpdateArgs {
        thread_id: "t1".into(),
        pinned: Some(true),
        settled: Some(true),
        name: Some("login".into()),
        ..UpdateArgs::default()
    };
    let placed = machines.call("place1", "wb_thread_update", json!(set));
    let call = next(&mut side).await;
    assert_eq!(call["call"], "updateSession");
    let mut args = call["args"].clone();
    args.as_object_mut().expect("arguments").remove("idempotencyKey");
    assert_eq!(
        args,
        json!({"session": "cs_1", "pinned": true, "settled": true, "name": "login"})
    );
    answer(&side, &call, row(true));
    assert_eq!(placed.await.expect("an answer"), Ok(Value::Null));
    let held = machines.thread("place1", "t1").expect("a session");
    assert!(held.pinned && held.aside.settled_at.is_some());
    assert_eq!(held.name.as_deref(), Some("login"));

    // "Keep in list" brings it back. A snooze ends at 0.
    let back = json!({"threadId": "t1", "settled": false, "keepListed": true, "snoozedUntil": 0});
    let placed = machines.call("place1", "wb_thread_update", back);
    let call = next(&mut side).await;
    assert_eq!(
        (&call["args"]["settled"], &call["args"]["snoozedUntil"]),
        (&json!(false), &json!("1970-01-01T00:00:00.000Z"))
    );
    answer(&side, &call, row(true));
    assert_eq!(placed.await.expect("an answer"), Ok(Value::Null));
    let held = machines.thread("place1", "t1").expect("a session");
    assert!(held.aside.settled_at.is_none() && held.aside.keep_listed);

    // A server from before the listing leaves the pin out, so the machine gets the call.
    let placed = machines.call("place1", "wb_thread_update", json!({"threadId": "t1", "pinned": false}));
    let call = next(&mut side).await;
    answer(&side, &call, row(false));
    assert_eq!(placed.await.expect("an answer"), Err(super::super::NOT_HERE.to_owned()));
    assert!(machines.thread("place1", "t1").expect("a session").pinned);
}
