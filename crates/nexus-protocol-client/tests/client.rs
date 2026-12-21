//! What the client does by itself: reconnects, resumes, sends again, refreshes its token and notices silence. The test
//! plays the server, and tokio's clock jumps to the next timer whenever everything waits.
#![cfg(not(target_family = "wasm"))]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::ops;
use nexus_protocol::session::SessionPush;
use nexus_protocol::wire::Seq;
use nexus_protocol_client::transport::{Incoming, MemoryServer, ServerSide, pair};
use nexus_protocol_client::{
    BoxFuture, CallError, Client, Config, Runtime, Status, Tokens, TokioRuntime, Watch, WatchItem,
};
use serde_json::{Map, Value, json};
use tokio::time::Instant;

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

/// Tokio's clock. Every random wait is the longest it may be, so a test knows when the client comes back.
#[derive(Default)]
struct Longest(TokioRuntime);

impl Runtime for Longest {
    fn now(&self) -> Duration {
        self.0.now()
    }

    fn sleep(&self, time: Duration) -> BoxFuture<()> {
        self.0.sleep(time)
    }

    fn jitter(&self) -> f64 {
        1.0
    }
}

struct Server(MemoryServer);

impl Server {
    /// The client's next connection, and its hello.
    async fn accept(&mut self) -> (Side, Value) {
        let mut side = Side(self.0.next().await.expect("a connection"));
        let hello = side.frame().await["hello"].clone();
        (side, hello)
    }

    /// The next connection, up.
    async fn up(&mut self) -> Side {
        let (side, _) = self.accept().await;
        side.hello(engine(), Value::Null);
        side
    }

    /// The next connection, up, with its own timings.
    async fn up_with(&mut self, ping_ms: u32, base_ms: u32, max_ms: u32) -> Side {
        let (side, _) = self.accept().await;
        side.hello_with(engine(), Value::Null, limits(ping_ms, base_ms, max_ms));
        side
    }
}

fn engine() -> Value {
    json!({"kind": "engine", "version": "1", "connection": "co_1"})
}

fn limits(ping_ms: u32, base_ms: u32, max_ms: u32) -> Value {
    json!({
        "frameBytes": 1000, "pingIntervalMs": ping_ms, "quietTimeoutMs": 45000, "reconnectBaseMs": base_ms,
        "reconnectMaxMs": max_ms,
    })
}

struct Side(ServerSide);

impl Side {
    async fn frame(&mut self) -> Value {
        serde_json::from_str(&self.0.receive().await.expect("a frame")).expect("JSON")
    }

    /// The next call, checked by name. Gives its id and its arguments.
    async fn call(&mut self, name: &str) -> (Value, Value) {
        let frame = self.frame().await;
        assert_eq!(frame["call"], name, "{frame}");
        (frame["id"].clone(), frame["args"].clone())
    }

    fn send(&self, frame: Value) {
        self.0.send(Incoming::Text(frame.to_string()));
    }

    fn hello(&self, server: Value, auth: Value) {
        self.hello_with(server, auth, limits(20_000, 1_000, 30_000));
    }

    fn hello_with(&self, server: Value, auth: Value, limits: Value) {
        self.send(json!({"hello": {
            "protocol": 2, "server": server, "features": ["sessions"], "auth": auth, "now": "2026-12-21T07:00:00Z",
            "limits": limits,
        }}));
    }

    fn events(&self, sub: u32, seqs: impl IntoIterator<Item = u64>) {
        let events: Vec<Value> = seqs
            .into_iter()
            .map(|seq| json!({"seq": seq, "at": "2026-12-21T07:00:00Z", "event": {"kind": "user", "text": "Hi"}}))
            .collect();
        self.send(json!({"event": "sessionEvents", "sub": sub, "payload": {"session": "cs_a", "events": events}}));
    }

    /// Takes the next `watchSession` and answers it. Gives the `after` it asked from.
    async fn watched(&mut self, sub: u32) -> u64 {
        let (id, args) = self.call("watchSession").await;
        self.send(json!({"id": id, "ok": {"sub": sub, "head": 9}}));
        args["after"].as_u64().expect("a seq")
    }

    fn close(&self, code: u16) {
        self.0.send(Incoming::Closed(Some(code)));
    }
}

fn start(tokens: impl Tokens) -> (Client, Server) {
    let (transport, server) = pair();
    let (client, driver) = Client::new(Config::new("test", "1", tokens), transport, Longest::default());
    nexus_task::spawn(driver.run());
    (client, Server(server))
}

async fn seqs(watch: &mut Watch<SessionPush>) -> Vec<u64> {
    match watch.next().await {
        Some(WatchItem::Push(SessionPush::Events(page))) => page.events.iter().map(|event| event.seq.0).collect(),
        other => panic!("expected events, got {other:?}"),
    }
}

async fn started(watch: &mut Watch<SessionPush>) -> u64 {
    match watch.next().await {
        Some(WatchItem::Started { after, .. }) => after.0,
        other => panic!("expected a start, got {other:?}"),
    }
}

fn args(value: Value) -> Map<String, Value> {
    value.as_object().cloned().expect("an object")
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
    assert_eq!(side.call("unwatch").await.1, json!({"sub": 1}));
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
    server.up_with(4_000, 1_000, 30_000).await;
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

#[tokio::test(start_paused = true)]
async fn dropping_a_watch_unwatches_and_dropping_the_client_closes() {
    let (client, mut server) = start("t".to_owned());
    let mut session = client.watch_session("cs_a", Seq(0));
    let mut side = server.up().await;
    side.watched(5).await;
    started(&mut session).await;
    drop(session);
    assert_eq!(side.call("unwatch").await.1, json!({"sub": 5}));

    // Dropped before the server's answer: the number to end comes with it.
    drop(client.watch_session("cs_b", Seq(0)));
    side.watched(6).await;
    assert_eq!(side.call("unwatch").await.1, json!({"sub": 6}));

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
