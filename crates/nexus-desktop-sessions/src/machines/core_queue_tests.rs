use nexus_protocol_client::transport::ServerSide;
use nexus_workbench::event::ThreadStatus;
use serde_json::json;

use super::super::core_calls::tests::{answer, next};
use super::super::core_log::tests::{connect, live, opened, push, watched};
use super::super::tests::until;
use super::*;

fn waits(turn: &str, text: &str, held: bool) -> Value {
    json!({"turn": turn, "text": text, "held": held})
}

fn queue(side: &ServerSide, queue: &Value) {
    push(side, "sessionQueue", json!({"session": "cs_1", "queue": queue}));
}

fn live_with(side: &ServerSide, queue: &Value) {
    let live = json!({"session": "cs_1", "head": 2, "partials": [], "prompts": [], "turn": null, "queue": queue});
    push(side, "sessionLive", live);
}

/// The messages the window shows on queue, without the one that waits on the machine (event 2). That one is first.
fn shown(machines: &Machines, machine: &str) -> Vec<(i64, String)> {
    let read = machines
        .transcript(machine, "t1", false)
        .expect("a page")
        .expect("a transcript");
    let mut rows = crate::code::queued(&read.blocks);
    assert_eq!(rows.next(), Some((2, "Two")));
    rows.map(|(seq, text)| (seq, text.to_owned())).collect()
}

fn named(rows: &[(i64, &str)]) -> Vec<(i64, String)> {
    rows.iter().map(|(seq, text)| (*seq, (*text).to_owned())).collect()
}

/// The next call, answered: its message and what it changes.
async fn changed(side: &mut ServerSide) -> (Value, Value) {
    let call = next(side).await;
    assert_eq!(call["call"], "changeQueuedMessage");
    answer(side, &call, json!({"ok": {}}));
    (call["args"]["message"].clone(), call["args"]["change"].clone())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_waits_on_gateway_shows_and_is_changed_there() {
    let machines = opened("queue1");
    let (_client, mut connections) = connect(&machines);
    machines.transcript("queue1", "t1", false);
    let mut side = watched(&mut connections, 2).await;
    live_with(
        &side,
        &json!([waits("tu_1", "Three", false), waits("tu_2", "Two", false)]),
    );
    until("the queue", || {
        shown(&machines, "queue1") == named(&[(-1, "Three"), (-2, "Two")])
    })
    .await;
    // The first one goes, and another comes. Two keeps its number.
    queue(
        &side,
        &json!([waits("tu_2", "Two", false), waits("tu_3", "Four", false)]),
    );
    until("the next queue", || {
        shown(&machines, "queue1") == named(&[(-2, "Two"), (-3, "Four")])
    })
    .await;

    let call = |call: &str, mut args: Value| {
        args["threadId"] = json!("t1");
        machines.call("queue1", call, args)
    };
    let done = call("wb_queue_move", json!({"seq": -3, "before": -2}));
    let moved = changed(&mut side).await;
    assert_eq!(moved, (json!("tu_3"), json!({"kind": "move", "position": 1})));
    assert_eq!(done.await.expect("an answer"), Ok(Value::Null));
    let last = call("wb_queue_move", json!({"seq": -2, "before": null}));
    let moved = changed(&mut side).await;
    assert_eq!(moved, (json!("tu_2"), json!({"kind": "move", "position": 2})));
    assert_eq!(last.await.expect("an answer"), Ok(Value::Null));

    // A rewrite holds the message and the one behind it. Save lets both go, after the new words.
    let held = call("wb_queue_hold", json!({"seq": -2, "on": true}));
    for turn in ["tu_2", "tu_3"] {
        let hold = changed(&mut side).await;
        assert_eq!(hold, (json!(turn), json!({"kind": "hold", "held": true})));
    }
    assert_eq!(held.await.expect("an answer"), Ok(Value::Null));
    let saved = call("wb_queue_edit", json!({"seq": -2, "text": "Two, again"}));
    let edit = changed(&mut side).await;
    assert_eq!(edit, (json!("tu_2"), json!({"kind": "edit", "text": "Two, again"})));
    for turn in ["tu_2", "tu_3"] {
        let hold = changed(&mut side).await;
        assert_eq!(hold, (json!(turn), json!({"kind": "hold", "held": false})));
    }
    assert_eq!(saved.await.expect("an answer"), Ok(Value::Null));

    let steered = call("wb_queue_steer", json!({"seq": -2}));
    assert_eq!(changed(&mut side).await, (json!("tu_2"), json!({"kind": "sendNow"})));
    assert_eq!(steered.await.expect("an answer"), Ok(Value::Null));

    // A refusal is the person's to read: the machine does not have this message.
    let cancelled = call("wb_queue_cancel", json!({"seq": -3}));
    let refused = next(&mut side).await;
    let error = json!({"type": "invalid_request_error", "code": "invalid_request", "message": "It left."});
    answer(&side, &refused, json!({"error": error}));
    assert_eq!(cancelled.await.expect("an answer"), Err("It left.".to_owned()));
    let gone = call("wb_queue_cancel", json!({"seq": -9}));
    assert_eq!(gone.await.expect("an answer"), Err(LEFT.to_owned()));
}

/// A message that waits, held by `by`. None: the server does not say who holds it.
fn held_by(turn: &str, by: Option<&str>) -> Value {
    let mut held = waits(turn, turn, true);
    if let Some(by) = by {
        held["heldBy"] = json!(by);
    }
    held
}

/// Whether the window shows message `seq` as paused.
fn paused(machines: &Machines, machine: &str, seq: i64) -> bool {
    let read = machines.transcript(machine, "t1", false).expect("a page");
    read.expect("a transcript").queue.is_held(seq)
}

/// What the app changes on the server with no act of the person.
async fn unasked(side: &mut ServerSide) -> Option<String> {
    let wait = std::time::Duration::from_millis(100);
    tokio::time::timeout(wait, side.receive()).await.ok().flatten()
}

/// The app starts, and opens a session where Stop, or the person on another device, holds a message back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_that_the_app_did_not_hold_stays_held_after_a_start() {
    let mut sent = Vec::new();
    let holders = [
        ("start1", Some("engine")),
        ("start2", Some("person")),
        ("start3", Some("someone")),
        ("start4", None),
    ];
    for (machine, by) in holders {
        let machines = opened(machine);
        let (_client, mut connections) = connect(&machines);
        machines.transcript(machine, "t1", false);
        let mut side = watched(&mut connections, 2).await;
        live_with(&side, &json!([held_by("tu_1", by)]));
        until("the queue", || shown(&machines, machine).len() == 1).await;
        assert!(paused(&machines, machine, -1), "held by {by:?}");
        sent.extend(unasked(&mut side).await.map(|call| (by, call)));
    }
    assert!(sent.is_empty(), "{sent:?}");
}

/// A message for the turn that runs waits for a moment on the server, then goes into that turn. A server that does not
/// say what waits gets none: it could hide one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_joins_the_turn_that_runs() {
    let machines = opened("queue3");
    let (_client, mut connections) = connect(&machines);
    let running = json!({
        "id": "t1", "projectId": "p1", "title": "T", "name": "t", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": ThreadStatus::Running, "costUsd": 0.0,
        "nexusSessions": [], "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1,
        "archived": false,
    });
    let running = serde_json::from_value(running).expect("a session");
    machines.with_server("queue3", |server| server.threads.insert("t1".into(), running));
    machines.transcript("queue3", "t1", false);
    let mut side = watched(&mut connections, 2).await;
    live(&side, 2, &json!([]));
    let up = |server: &mut Server| server.followed["t1"].streams_over_core();
    until("the session", || machines.with_server("queue3", up) == Some(true)).await;
    for queued in [false, true] {
        let sent = machines.send_over_core("queue3", "t1", "m_0", "Early", queued).await;
        assert!(!sent.expect("an answer"));
    }

    queue(&side, &json!([]));
    let told = |server: &mut Server| server.followed["t1"].queue.is_told();
    until("the queue", || machines.with_server("queue3", told) == Some(true)).await;
    for (queued, id) in [(false, "m_1"), (true, "m_2")] {
        let send = {
            let machines = machines.clone();
            nexus_task::spawn(async move { machines.send_over_core("queue3", "t1", id, "Look here", queued).await })
        };
        let call = next(&mut side).await;
        assert_eq!(
            (&call["call"], &call["args"]["idempotencyKey"]),
            (&json!("sendSessionMessage"), &json!(id))
        );
        answer(
            &side,
            &call,
            json!({"ok": {"turn": "tu_1", "queued": true, "position": 3}}),
        );
        if !queued {
            assert_eq!(changed(&mut side).await, (json!("tu_1"), json!({"kind": "sendNow"})));
        }
        assert!(send.await.expect("a task").expect("an answer"));
    }
}

#[test]
fn the_machines_messages_go_first() {
    let mut queue = CoreQueue::default();
    let one = |turn: &str| QueuedMessage {
        turn: turn.into(),
        text: turn.into(),
        held: false,
        held_by: None,
        error: None,
    };
    assert!(queue.take(Some(vec![one("tu_1"), one("tu_2")])).is_empty());
    assert_eq!(queue.place(-2, Some(7)), Some(1));
    assert_eq!(queue.place(-1, None), Some(2));
    assert_eq!(queue.place(-1, Some(-9)), None);
    let moved = json!({"threadId": "t1", "seq": 7, "before": -1});
    assert_eq!(for_machine("wb_queue_move", moved)["before"], Value::Null);
    let moved = json!({"threadId": "t1", "seq": 7, "before": 5});
    assert_eq!(for_machine("wb_queue_move", moved)["before"], 5);
    queue.forget();
    assert!(!queue.is_told() && queue.shown().is_empty());
}
