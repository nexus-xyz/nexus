//! What the client does by itself: reconnects, resumes, sends again, refreshes its token and notices silence. The test
//! plays the server, and tokio's clock jumps to the next timer whenever everything waits.
#![cfg(not(target_family = "wasm"))]

mod server;
mod terminals;
mod trouble;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::ops;
use nexus_protocol::wire::Seq;
use nexus_protocol_client::transport::Incoming;
use nexus_protocol_client::{BoxFuture, CallError, Client, Status, Tokens, WatchItem};
use serde_json::{Map, json};
use tokio::time::Instant;

use server::{args, engine, seqs, start, started};

/// Gives `token-1`, `token-2`, … and keeps whether each was asked for as fresh.
#[derive(Clone, Default)]
struct Counted(Arc<Mutex<Vec<bool>>>);

impl Tokens for Counted {
    fn token(&self, fresh: bool) -> BoxFuture<Result<String, String>> {
        let mut asked = self.0.lock().expect("the list");
        asked.push(fresh);
        Box::pin(std::future::ready(Ok(format!("token-{}", asked.len()))))
    }
}

#[tokio::test(start_paused = true)]
async fn after_a_drop_every_subscription_goes_on_where_it_was() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_session("cs_a", Seq(0));
    let mut rows = client.watch_sessions(WatchSessionsArgs::default());
    let mut side = server.up().await;
    assert_eq!(side.watched(1).await, 0);
    let (id, _) = side.call("watchSessions").await;
    side.send(json!({"id": id, "ok": {"sub": 2}}));
    side.events(1, [1, 2]);
    assert_eq!(started(&mut session).await, 0);
    assert_eq!(seqs(&mut session).await, [1, 2]);

    side.close(1012);
    let dropped = Instant::now();
    let mut side = server.up().await;
    assert_eq!(dropped.elapsed().as_millis(), 1_000);
    assert_eq!(side.watched(7).await, 2, "from the last event the app has");
    side.call("watchSessions").await;
    side.events(7, [2, 3]);
    assert_eq!(started(&mut session).await, 2);
    assert_eq!(seqs(&mut session).await, [3], "the overlap is skipped");
    assert!(matches!(rows.next().await, Some(WatchItem::Started { .. })));
}

#[tokio::test(start_paused = true)]
async fn a_gap_or_a_lag_starts_the_session_again_without_the_app() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_session("cs_a", Seq(0));
    let mut side = server.up().await;
    side.watched(1).await;
    started(&mut session).await;
    side.events(1, [1, 3]);
    assert_eq!(seqs(&mut session).await, [1], "nothing after the gap");
    assert_eq!(side.unwatched().await, json!({"sub": 1}));
    assert_eq!(side.watched(2).await, 1);
    started(&mut session).await;
    side.events(2, [2, 3]);
    assert_eq!(seqs(&mut session).await, [2, 3]);

    // A server that lags at once, again and again, gets a growing pause between watches.
    let lagged = |sub: u32| json!({"event": "lagged", "sub": sub, "payload": {"session": "cs_a", "after": 3}});
    let begin = Instant::now();
    let mut waits = Vec::new();
    for sub in 2..6 {
        side.send(lagged(sub));
        assert_eq!(side.watched(sub + 1).await, 3);
        waits.push(begin.elapsed().as_secs());
    }
    assert_eq!(waits, [0, 1, 3, 7]);
}

#[tokio::test(start_paused = true)]
async fn a_list_that_lags_before_its_last_page_waits_longer_each_time() {
    let (client, mut server) = start("t".to_owned());
    let _rows = client.watch_sessions(WatchSessionsArgs::default());
    let mut side = server.up().await;
    let begin = Instant::now();
    let mut waits = Vec::new();
    for sub in 1..5 {
        let (id, _) = side.call("watchSessions").await;
        waits.push(begin.elapsed().as_secs());
        side.send(json!({"id": id, "ok": {"sub": sub}}));
        let page = json!({"reset": true, "more": true, "rows": [], "removed": []});
        side.send(json!({"event": "sessionsChanged", "sub": sub, "payload": page}));
        side.send(json!({"event": "lagged", "sub": sub, "payload": {}}));
    }
    assert_eq!(waits, [0, 0, 1, 3]);
}

#[tokio::test(start_paused = true)]
async fn a_frame_from_a_later_version_is_skipped() {
    let (client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    side.send(json!({"news": 1}));
    let read = client.request("ping", Map::new());
    let (id, _) = side.call("ping").await;
    side.send(json!({"id": id, "ok": {}}));
    assert!(read.await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn only_calls_that_are_safe_to_repeat_go_out_again_and_in_order() {
    let (client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    let keyed = args(json!({"session": "cs_a", "text": "Hi", "idempotencyKey": "k"}));
    let send = client.request("sendSessionMessage", keyed);
    let delete = client.request(
        "deleteSession",
        args(json!({"session": "cs_a", "idempotencyKey": "k2"})),
    );
    let read = client.request("getSession", args(json!({"session": "cs_a"})));
    let unsafe_change = client.request("answerUiRequest", args(json!({"id": "ui_1"})));
    for call in ["sendSessionMessage", "deleteSession", "getSession", "answerUiRequest"] {
        side.call(call).await;
    }
    side.close(1011);
    assert_eq!(unsafe_change.await, Err(CallError::Lost));
    // It never left, so it is safe whatever it is.
    let offline = client.request("answerUiRequest", args(json!({"id": "ui_2"})));

    let mut side = server.up().await;
    // The delete still follows the message: the other way round, the message is lost.
    for call in ["sendSessionMessage", "deleteSession", "getSession", "answerUiRequest"] {
        let (id, _) = side.call(call).await;
        side.send(json!({"id": id, "ok": {"call": call}}));
    }
    assert_eq!(send.await.expect("sent")["call"], "sendSessionMessage");
    assert_eq!(delete.await.expect("deleted")["call"], "deleteSession");
    assert_eq!(read.await.expect("read")["call"], "getSession");
    assert_eq!(offline.await.expect("sent")["call"], "answerUiRequest");
}

#[tokio::test(start_paused = true)]
async fn a_silent_connection_gets_a_ping_and_then_a_new_connection() {
    let (_client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    let begin = Instant::now();
    tokio::time::sleep(Duration::from_secs(10)).await;
    side.0.send(Incoming::Activity);
    let (id, _) = side.call("ping").await;
    assert_eq!(begin.elapsed().as_secs(), 35, "25 s after the last sign of life");
    side.send(json!({"id": id, "ok": {"now": "2026-12-21T07:00:35Z"}}));
    side.call("ping").await;
    assert_eq!(begin.elapsed().as_secs(), 60);
    let _silent = server.up_with(4_000, 1_000, 30_000).await;
    assert_eq!(
        begin.elapsed().as_secs(),
        81,
        "a ping interval without an answer, then the first wait"
    );

    // The new server pings more often.
    server.up().await;
    assert_eq!(begin.elapsed().as_secs(), 81 + 5 + 4 + 2);
}

#[tokio::test(start_paused = true)]
async fn the_last_hello_says_how_long_to_wait_before_a_reconnect() {
    let (_client, mut server) = start("t".to_owned());
    let mut waits = Vec::new();
    let (side, _) = server.accept().await;
    // Before any hello: 1 s.
    let mut closed = Instant::now();
    side.close(1012);
    for up in [0, 0, 0, 9, 10] {
        let side = server.up_with(60_000, 3_000, 10_000).await;
        waits.push(closed.elapsed().as_secs());
        tokio::time::sleep(Duration::from_secs(up)).await;
        closed = Instant::now();
        side.close(1012);
    }
    server.up().await;
    waits.push(closed.elapsed().as_secs());
    assert_eq!(
        waits,
        [1, 6, 10, 10, 10, 3],
        "3 s, doubled up to 10 s; 10 s up starts over"
    );
}

#[tokio::test(start_paused = true)]
async fn the_token_is_replaced_before_it_ends_and_after_the_server_says_it_ended() {
    let tokens = Counted::default();
    let (_client, mut server) = start(tokens.clone());
    let (mut side, hello) = server.accept().await;
    assert_eq!(hello["token"], "token-1");
    let begin = Instant::now();
    let gateway = json!({"kind": "gateway", "version": "1", "connection": "co_1"});
    side.hello(gateway, json!({"person": "pe_1", "expiresAt": "2026-12-21T07:05:00Z"}));
    let answer_pings = async {
        loop {
            let frame = side.frame().await;
            if frame["call"] == "refreshAuth" {
                break frame;
            }
            side.send(json!({"id": frame["id"], "ok": {"now": "2026-12-21T07:00:00Z"}}));
        }
    };
    let refresh = answer_pings.await;
    assert_eq!(begin.elapsed().as_secs(), 240, "a minute before the token ends");
    assert_eq!(refresh["args"]["token"], "token-2");

    side.close(4001);
    let closed = Instant::now();
    let (_, hello) = server.accept().await;
    assert_eq!(hello["token"], "token-3");
    assert!(closed.elapsed().is_zero(), "a new token needs no wait");
    assert_eq!(*tokens.0.lock().expect("the list"), [false, true, true]);
}

/// The status after the ones that pass by.
async fn stopped(client: &Client) -> (Option<u16>, String) {
    let mut changes = client.status_changes();
    loop {
        if let Status::Stopped { code, error } = changes.next().await.expect("a status") {
            return (code, error.map(|error| error.code).unwrap_or_default());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_refusal_counts_when_the_server_never_closes() {
    let tokens = Counted::default();
    let (client, mut server) = start(tokens.clone());
    let refusal = |kind: &str, code: &str| json!({"error": {"type": kind, "code": code, "message": "No."}});
    // A new token first, and the reason is still there when that one is refused too.
    let (first, _) = server.accept().await;
    first.send(refusal("authentication_error", "invalid_token"));
    let (second, _) = server.accept().await;
    second.send(refusal("authentication_error", "invalid_token"));
    assert_eq!(stopped(&client).await, (None, "invalid_token".to_owned()));
    assert_eq!(*tokens.0.lock().expect("the list"), [false, true]);

    client.reconnect();
    let (side, _) = server.accept().await;
    side.send(refusal("invalid_request_error", "protocol_unsupported"));
    assert_eq!(stopped(&client).await, (None, "protocol_unsupported".to_owned()));
}

#[tokio::test(start_paused = true)]
async fn a_call_refused_for_its_token_goes_again_with_a_new_one() {
    let tokens = Counted::default();
    let (client, mut server) = start(tokens.clone());
    let refusal =
        |id| json!({"id": id, "error": {"type": "authentication_error", "code": "invalid_token", "message": "No."}});
    let begin = Instant::now();
    // The server refuses each call at once, and closes the connection seconds later. No key: the app could not repeat it.
    let mut side = server.up().await;
    let answer = client.request("stopSession", args(json!({"session": "cs_a"})));
    let (id, _) = side.call("stopSession").await;
    side.send(refusal(id));
    let mut side = server.up().await;
    let (id, _) = side.call("stopSession").await;
    side.send(json!({"id": id, "ok": {}}));
    assert!(answer.await.is_ok());

    let mut session = client.watch_session("cs_a", Seq(4));
    let (id, _) = side.call("watchSession").await;
    assert!(begin.elapsed().is_zero(), "the app waits for nothing");
    side.send(refusal(id));
    let mut side = server.up().await;
    assert_eq!(side.watched(1).await, 4);
    assert_eq!(started(&mut session).await, 4, "the app hears of no refusal");
    assert_eq!(*tokens.0.lock().expect("the list"), [false, true, true]);
}

#[tokio::test(start_paused = true)]
async fn a_hello_without_the_reconnect_limits_gets_the_specs_waits() {
    let (client, mut server) = start("t".to_owned());
    let old = json!({"frameBytes": 1000, "pingIntervalMs": 20_000, "quietTimeoutMs": 45_000});
    let mut waits = Vec::new();
    let mut closed = Instant::now();
    for _ in 0..4 {
        let (side, _) = server.accept().await;
        waits.push(closed.elapsed().as_secs());
        side.hello_with(engine(), serde_json::Value::Null, old.clone());
        tokio::time::sleep(Duration::from_millis(1)).await;
        assert_eq!(client.status(), Status::Up);
        closed = Instant::now();
        side.close(1012);
    }
    assert_eq!(waits, [0, 1, 2, 4]);
}

#[tokio::test(start_paused = true)]
async fn a_server_that_states_days_is_not_believed() {
    let (_client, mut server) = start("t".to_owned());
    let mut side = server.up_with(u32::MAX, u32::MAX, u32::MAX).await;
    let begin = Instant::now();
    side.call("ping").await;
    assert_eq!(begin.elapsed().as_secs(), 750, "a quarter past ten minutes");
    side.close(1012);
    let closed = Instant::now();
    server.up().await;
    assert_eq!(closed.elapsed().as_secs(), 600);
}

#[tokio::test(start_paused = true)]
async fn a_refusal_stops_the_client_until_the_app_tries_again() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_session("cs_a", Seq(4));
    let mut status = client.status_changes();
    let (side, _) = server.accept().await;
    side.send(json!({"error": {"type": "permission_error", "code": "client_scope", "message": "No."}}));
    side.close(1008);
    let stopped = status
        .by_ref()
        .filter(|status| std::future::ready(matches!(status, Status::Stopped { .. })))
        .next()
        .await;
    let Some(Status::Stopped { code, error }) = stopped else {
        panic!("not stopped");
    };
    assert_eq!(
        (code, error.expect("the reason").code.as_str()),
        (Some(1008), "client_scope")
    );
    assert_eq!(client.request("ping", Map::new()).await, Err(CallError::NotConnected));

    client.reconnect();
    let mut side = server.up().await;
    assert_eq!(side.watched(1).await, 4, "the subscription was kept");
    assert_eq!(started(&mut session).await, 4);
}

#[tokio::test(start_paused = true)]
async fn a_refused_watch_is_tried_again_only_when_that_can_help() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_session("cs_a", Seq(0));
    let mut side = server.up().await;
    let (id, _) = side.call("watchSession").await;
    let begin = Instant::now();
    let busy = json!({"type": "rate_limit_error", "code": "rate_limited", "message": "Wait.", "nexus": {"retryAfterMs": 7000}});
    side.send(json!({"id": id, "error": busy}));
    let (id, _) = side.call("watchSession").await;
    assert_eq!(begin.elapsed().as_secs(), 7);
    let gone = json!({"type": "not_found", "code": "session_not_found", "message": "No session."});
    side.send(json!({"id": id, "error": gone}));
    let Some(WatchItem::Ended(error)) = session.next().await else {
        panic!("not ended");
    };
    assert_eq!(error.code, "session_not_found");
    assert_eq!(session.next().await, None, "the stream ends with it");
}

/// An engine that has no sign-in yet does not say when it has one.
#[tokio::test(start_paused = true)]
async fn a_watch_refused_for_a_missing_sign_in_comes_back_by_itself() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_session("cs_a", Seq(0));
    let mut side = server.up().await;
    let begin = Instant::now();
    let mut asked = Vec::new();
    let out = json!({"type": "authentication_error", "code": "engine_signed_out", "message": "No sign-in."});
    for _ in 0..7 {
        let (id, _) = side.call("watchSession").await;
        asked.push(begin.elapsed().as_secs());
        side.send(json!({"id": id, "error": out}));
    }
    let waits: Vec<u64> = asked.windows(2).map(|two| two[1] - two[0]).collect();
    assert_eq!(waits, [1, 1, 2, 4, 4, 4]);
    side.watched(5).await;
    assert_eq!(started(&mut session).await, 0, "the app hears of no refusal");
}

#[tokio::test(start_paused = true)]
async fn dropping_a_watch_unwatches_and_dropping_the_client_closes() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_session("cs_a", Seq(0));
    let mut side = server.up().await;
    side.watched(5).await;
    started(&mut session).await;
    drop(session);
    assert_eq!(side.unwatched().await, json!({"sub": 5}));

    // Dropped before the server's answer: the number to end comes with it.
    drop(client.watch_session("cs_b", Seq(0)));
    side.watched(6).await;
    assert_eq!(side.unwatched().await, json!({"sub": 6}));

    drop(client);
    assert_eq!(side.0.receive().await, None);
}

#[tokio::test(start_paused = true)]
async fn a_call_fails_when_it_cannot_be_sent_or_answered() {
    let (client, mut server) = start("t".to_owned());
    let _side = server.up().await;
    let large = client
        .request("getSession", args(json!({"session": "x".repeat(2000)})))
        .await;
    assert!(
        matches!(large, Err(CallError::TooLarge { limit: 1000, .. })),
        "{large:?}"
    );

    let begin = Instant::now();
    let turn = client.request(
        "getTurn",
        args(json!({"session": "cs_a", "turn": "tu_1", "waitMs": 2000})),
    );
    assert_eq!(turn.await, Err(CallError::TimedOut));
    assert_eq!(
        begin.elapsed().as_secs(),
        32,
        "30 s, and the time the server may hold it"
    );
}

#[tokio::test(start_paused = true)]
async fn a_typed_call_reads_its_answer() {
    let (client, mut server) = start("t".to_owned());
    let mut side = server.up().await;
    let ping = client.call::<ops::Ping>(&Default::default());
    let (id, args) = side.call("ping").await;
    assert_eq!(args, json!({}));
    side.send(json!({"id": id, "ok": {"now": "2026-12-21T07:00:00Z"}}));
    assert_eq!(ping.await.expect("an answer").now.0, "2026-12-21T07:00:00Z");
}
