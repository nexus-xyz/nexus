//! Servers that are slow, dead or wrong, and an app that stops reading.

use std::time::Duration;

use futures::{FutureExt, StreamExt};
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::wire::Seq;
use nexus_protocol_client::transport::{Incoming, pair_that_answers_pings};
use nexus_protocol_client::{CallError, Client, Config, TokioRuntime, WatchItem};
use serde_json::{Map, Value, json};
use tokio::time::Instant;

use crate::server::{Side, args, engine, seqs, start, started};

fn error_code<P: std::fmt::Debug>(item: Option<WatchItem<P>>) -> String {
    match item {
        Some(WatchItem::Ended(error)) => error.code,
        other => panic!("expected the end, got {other:?}"),
    }
}

/// Nothing more comes from the client for now.
async fn quiet(side: &mut Side) {
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert_eq!(side.0.try_receive(), None);
}

#[tokio::test(start_paused = true)]
async fn a_watch_answer_that_comes_too_late_is_unwatched() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_session("cs_a", Seq(0));
    let mut side = server.up().await;
    let (late, _) = side.call("watchSession").await;
    let next = loop {
        let frame = side.frame().await;
        if frame["call"] == "watchSession" {
            break frame["id"].clone();
        }
        side.send(json!({"id": frame["id"], "ok": {"now": "2026-12-21T07:00:00Z"}}));
    };
    side.send(json!({"id": late, "ok": {"sub": 1, "head": 9}}));
    assert_eq!(side.unwatched().await, json!({"sub": 1}));
    side.send(json!({"id": next, "ok": {"sub": 2, "head": 9}}));
    side.events(1, [1]);
    side.events(2, [1, 2]);
    assert_eq!(started(&mut session).await, 0);
    assert_eq!(seqs(&mut session).await, [1, 2], "only from the second subscription");
}

#[tokio::test(start_paused = true)]
async fn asking_to_reconnect_while_connected_finds_a_dead_socket_soon() {
    let (client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    client.reconnect();
    let (id, _) = side.call("ping").await;
    side.send(json!({"id": id, "ok": {"now": "2026-12-21T07:00:00Z"}}));
    tokio::time::sleep(Duration::from_secs(10)).await;
    quiet(&mut side).await;

    // The socket looks open, but nothing answers any more.
    let begin = Instant::now();
    client.reconnect();
    client.reconnect();
    side.call("ping").await;
    quiet(&mut side).await;
    server.up().await;
    // Tokio's timers count whole milliseconds and round up, so each of the two waits can end 1 ms later.
    let found = begin.elapsed().as_millis();
    assert!(
        (2_500..2_600).contains(&found),
        "1.5 s for the answer, then the first wait of 1 s, not {found} ms"
    );
}

#[tokio::test(start_paused = true)]
async fn a_server_that_still_sends_is_not_silent() {
    let (client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    let read = client.request(
        "getTurn",
        args(json!({"session": "cs_a", "turn": "tu_1", "waitMs": 60_000})),
    );
    side.call("getTurn").await;
    side.call("ping").await;
    // A long backlog is ahead of the answer.
    for _ in 0..12 {
        tokio::time::sleep(Duration::from_secs(2)).await;
        side.0.send(Incoming::Activity);
    }
    quiet(&mut side).await;
    assert_eq!(client.status(), nexus_protocol_client::Status::Up);
    // The same connection still carries the call.
    assert_eq!(read.now_or_never(), None);
}

#[tokio::test(start_paused = true)]
async fn an_app_that_stops_reading_gets_the_rest_once_it_reads_again() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_session("cs_a", Seq(0));
    let mut side = server.up().await;
    side.watched(1).await;
    let page = |seq: u64| {
        json!({"event": "sessionEvents", "sub": 1, "payload": {"session": "cs_a", "events": [
            {"seq": seq, "at": "2026-12-21T07:00:00Z", "event": {"kind": "user", "text": "x".repeat(1 << 20)}}
        ]}})
    };
    for seq in 1..=7 {
        side.send(page(seq));
    }
    quiet(&mut side).await;
    for seq in 8..=30 {
        side.send(page(seq));
    }
    assert_eq!(side.unwatched().await, json!({"sub": 1}), "over 8 MiB wait");
    quiet(&mut side).await;
    assert_eq!(started(&mut session).await, 0);
    for seq in 1..=8 {
        quiet(&mut side).await;
        assert_eq!(seqs(&mut session).await, [seq]);
    }
    assert_eq!(side.watched(2).await, 8, "from the last event the app has");
    side.events(2, [9]);
    assert_eq!(started(&mut session).await, 8);
    assert_eq!(seqs(&mut session).await, [9]);
}

#[tokio::test(start_paused = true)]
async fn an_answer_that_cannot_be_read_fails_its_call_at_once() {
    let (client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    let begin = Instant::now();
    for answer in [
        json!({"ok": null}),
        json!({"error": {"type": "not_found", "code": "x"}}),
    ] {
        let read = client.request("ping", Map::new());
        let (id, _) = side.call("ping").await;
        let mut frame = answer;
        frame["id"] = id;
        side.send(frame);
        let read = read.await;
        assert!(matches!(read, Err(CallError::Unreadable(_))), "{read:?}");
    }
    let mut session = client.watch_session("cs_a", Seq(0));
    let (id, _) = side.call("watchSession").await;
    side.send(json!({"id": id, "ok": null}));
    assert_eq!(error_code(session.next().await), "unreadable_push");
    assert!(begin.elapsed().is_zero());
}

#[tokio::test(start_paused = true)]
async fn a_watch_that_is_too_large_to_send_ends() {
    let (client, mut server) = start("t".to_owned());
    let _side = server.up().await;
    let filter = WatchSessionsArgs {
        project: Some("x".repeat(2000)),
        ..WatchSessionsArgs::default()
    };
    let mut rows = client.watch_sessions(filter);
    assert_eq!(error_code(rows.next().await), "call_too_large");
}

#[tokio::test(start_paused = true)]
async fn a_call_the_app_gave_up_on_before_it_left_never_goes_out() {
    let (client, mut server) = start("t".to_owned());
    let stop = json!({"session": "cs_a", "idempotencyKey": "k"});
    drop(client.request("stopSession", args(stop.clone())));
    let kept = client.request("interruptSession", args(stop));
    let mut side = server.up().await;
    side.call("interruptSession").await;
    drop(kept);
    quiet(&mut side).await;
}

#[tokio::test(start_paused = true)]
async fn a_call_finds_a_dead_connection_within_five_seconds_and_goes_out_again() {
    let (client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    tokio::time::sleep(Duration::from_secs(10)).await;
    let begin = Instant::now();
    let message = json!({"session": "cs_a", "text": "Hi", "idempotencyKey": "k"});
    let sent = client.request("sendSessionMessage", args(message.clone()));
    assert_eq!(side.call("sendSessionMessage").await.1, message);
    side.call("ping").await;
    assert_eq!(begin.elapsed().as_secs(), 2);
    let mut side = server.up().await;
    assert_eq!(begin.elapsed().as_secs(), 6, "3 s for the answer, then the first wait");
    // The same key: a server that took the first one does nothing.
    let (id, again) = side.call("sendSessionMessage").await;
    assert_eq!(again, message);
    side.send(json!({"id": id, "ok": {"turn": "tu_1"}}));
    assert_eq!(sent.await.expect("sent")["turn"], "tu_1");
}

#[tokio::test(start_paused = true)]
async fn a_server_that_takes_a_minute_for_a_call_keeps_its_connection() {
    let (client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    let begin = Instant::now();
    let held = json!({"session": "cs_a", "turn": "tu_1", "waitMs": 60_000});
    let read = client.request("getTurn", args(held));
    let (turn, _) = side.call("getTurn").await;
    for at in [2, 6, 14, 30, 55] {
        let (id, _) = side.call("ping").await;
        assert_eq!(begin.elapsed().as_secs(), at, "it asks less and less");
        side.send(json!({"id": id, "ok": {"now": "2026-12-21T07:00:00Z"}}));
    }
    side.send(json!({"id": turn, "ok": {"turn": {}}}));
    assert!(read.await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn a_save_of_ten_seconds_ends_well_and_goes_out_once() {
    let (client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    let begin = Instant::now();
    let save = json!({"session": "cs_a", "action": {"kind": "push"}, "idempotencyKey": "k"});
    let saved = client.request("runSessionGit", args(save));
    let (id, _) = side.call("runSessionGit").await;
    for at in [2, 6] {
        let (ping, _) = side.call("ping").await;
        assert_eq!(begin.elapsed().as_secs(), at);
        side.send(json!({"id": ping, "ok": {"now": "2026-12-21T07:00:00Z"}}));
    }
    tokio::time::sleep(Duration::from_secs(4)).await;
    quiet(&mut side).await;
    side.send(json!({"id": id, "ok": {"branch": "main"}}));
    assert_eq!(saved.await.expect("saved")["branch"], "main");
}

/// The tests of an app use this server on a real clock, so only a slow machine would show a fault in it.
#[tokio::test(start_paused = true)]
async fn a_played_server_that_answers_pings_hears_none_and_still_ends_its_connection() {
    let (transport, mut connections) = pair_that_answers_pings();
    let config = Config::new("test", "1", "t".to_owned());
    let (client, driver) = Client::new(config, transport, TokioRuntime::default());
    nexus_task::spawn(driver.run());
    let mut side = Side(connections.next().await.expect("a connection"));
    side.frame().await;
    side.hello(engine(), Value::Null);
    let read = client.request("getSession", args(json!({"session": "cs_a"})));
    let (id, _) = side.call("getSession").await;
    tokio::time::sleep(Duration::from_secs(10)).await;
    quiet(&mut side).await;
    side.send(json!({"id": id, "ok": {}}));
    assert!(read.await.is_ok());
    drop(side);
    assert!(connections.next().await.is_some(), "the client comes back");
}

/// Each page takes 9 s, and the answer to a `ping` can only come after it.
async fn slow_page(side: &mut Side) {
    let (page, _) = side.call("listSessionEvents").await;
    tokio::time::sleep(Duration::from_secs(9)).await;
    side.send(json!({"id": page, "ok": {"events": [], "head": 0}}));
    let (ping, _) = side.call("ping").await;
    side.send(json!({"id": ping, "ok": {"now": "2026-12-21T07:00:00Z"}}));
}

#[tokio::test(start_paused = true)]
async fn a_slow_line_loses_one_connection_and_then_none() {
    let (client, mut server) = start("t".to_owned());
    let page = || client.request("listSessionEvents", args(json!({"session": "cs_a"})));
    let first = page();
    let mut side = server.up().await;
    side.call("listSessionEvents").await;
    let mut side = server.up().await;
    slow_page(&mut side).await;
    assert!(first.await.is_ok());
    for _ in 0..3 {
        let next = page();
        slow_page(&mut side).await;
        assert!(next.await.is_ok());
    }
    assert_eq!(client.status(), nexus_protocol_client::Status::Up);
}
