//! The server's side, as a test plays it.

use std::time::Duration;

use futures::StreamExt;
use nexus_protocol::session::SessionPush;
use nexus_protocol_client::transport::{Incoming, MemoryServer, ServerSide, pair};
use nexus_protocol_client::{BoxFuture, Client, Config, Runtime, Tokens, TokioRuntime, Watch, WatchItem};
use serde_json::{Map, Value, json};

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

pub(crate) struct Server(MemoryServer);

impl Server {
    /// The client's next connection, and its hello.
    pub(crate) async fn accept(&mut self) -> (Side, Value) {
        let mut side = Side(self.0.next().await.expect("a connection"));
        let hello = side.frame().await["hello"].clone();
        (side, hello)
    }

    /// The next connection, up.
    pub(crate) async fn up(&mut self) -> Side {
        let (side, _) = self.accept().await;
        side.hello(engine(), Value::Null);
        side
    }

    /// The next connection, up, with its own timings.
    pub(crate) async fn up_with(&mut self, ping_ms: u32, base_ms: u32, max_ms: u32) -> Side {
        let (side, _) = self.accept().await;
        side.hello_with(engine(), Value::Null, limits(ping_ms, base_ms, max_ms));
        side
    }
}

pub(crate) fn engine() -> Value {
    json!({"kind": "engine", "version": "1", "connection": "co_1"})
}

pub(crate) fn limits(ping_ms: u32, base_ms: u32, max_ms: u32) -> Value {
    json!({
        "frameBytes": 1000, "pingIntervalMs": ping_ms, "quietTimeoutMs": 45000, "reconnectBaseMs": base_ms,
        "reconnectMaxMs": max_ms,
    })
}

pub(crate) struct Side(pub(crate) ServerSide);

impl Side {
    pub(crate) async fn frame(&mut self) -> Value {
        serde_json::from_str(&self.0.receive().await.expect("a frame")).expect("JSON")
    }

    /// The next call, checked by name. Gives its id and its arguments.
    pub(crate) async fn call(&mut self, name: &str) -> (Value, Value) {
        let frame = self.frame().await;
        assert_eq!(frame["call"], name, "{frame}");
        (frame["id"].clone(), frame["args"].clone())
    }

    pub(crate) fn send(&self, frame: Value) {
        self.0.send(Incoming::Text(frame.to_string()));
    }

    pub(crate) fn hello(&self, server: Value, auth: Value) {
        self.hello_with(server, auth, limits(20_000, 1_000, 30_000));
    }

    pub(crate) fn hello_with(&self, server: Value, auth: Value, limits: Value) {
        self.send(json!({"hello": {
            "protocol": 2, "server": server, "features": ["sessions"], "auth": auth, "now": "2026-12-21T07:00:00Z",
            "limits": limits,
        }}));
    }

    pub(crate) fn events(&self, sub: u32, seqs: impl IntoIterator<Item = u64>) {
        let events: Vec<Value> = seqs
            .into_iter()
            .map(|seq| json!({"seq": seq, "at": "2026-12-21T07:00:00Z", "event": {"kind": "user", "text": "Hi"}}))
            .collect();
        self.send(json!({"event": "sessionEvents", "sub": sub, "payload": {"session": "cs_a", "events": events}}));
    }

    /// Takes the next `watchSession` and answers it. Gives the `after` it asked from.
    pub(crate) async fn watched(&mut self, sub: u32) -> u64 {
        let (id, args) = self.call("watchSession").await;
        self.send(json!({"id": id, "ok": {"sub": sub, "head": 9}}));
        args["after"].as_u64().expect("a seq")
    }

    /// Takes the next `unwatch` and answers it. Gives its arguments.
    pub(crate) async fn unwatched(&mut self) -> Value {
        let (id, args) = self.call("unwatch").await;
        self.send(json!({"id": id, "ok": {}}));
        args
    }

    pub(crate) fn close(&self, code: u16) {
        self.0.send(Incoming::Closed(Some(code)));
    }
}

pub(crate) fn start(tokens: impl Tokens) -> (Client, Server) {
    let (transport, server) = pair();
    let (client, driver) = Client::new(Config::new("test", "1", tokens), transport, Longest::default());
    nexus_task::spawn(driver.run());
    (client, Server(server))
}

pub(crate) async fn seqs(watch: &mut Watch<SessionPush>) -> Vec<u64> {
    match watch.next().await {
        Some(WatchItem::Push(SessionPush::Events(page))) => page.events.iter().map(|event| event.seq.0).collect(),
        other => panic!("expected events, got {other:?}"),
    }
}

pub(crate) async fn started(watch: &mut Watch<SessionPush>) -> u64 {
    match watch.next().await {
        Some(WatchItem::Started { after, .. }) => after.0,
        other => panic!("expected a start, got {other:?}"),
    }
}

pub(crate) fn args(value: Value) -> Map<String, Value> {
    value.as_object().cloned().expect("an object")
}
