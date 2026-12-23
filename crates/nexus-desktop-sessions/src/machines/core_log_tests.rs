use std::time::Duration;

use nexus_protocol_client::transport::{Incoming, MemoryServer, ServerSide, pair};
use nexus_protocol_client::{Client, Config, TokioRuntime};
use nexus_workbench::api::PROTOCOL;
use serde_json::{Value, json};

use super::super::tests::{Fake, machines, until};
use super::*;

/// A cloud machine with session `t1`, which Gateway calls `cs_1`. The window read events 1 and 2 of it from Gateway.
pub(in super::super) fn opened(machine: &str) -> Arc<Machines> {
    let machines = machines(&Fake::new(PROTOCOL));
    let cloud = nexus_desktop_core::settings::CloudSetting {
        session_id: Some("cs_1".into()),
        thread_id: Some("t1".into()),
        ..Default::default()
    };
    machines.sync(&nexus_desktop_core::settings::Settings {
        machines: vec![nexus_desktop_core::settings::MachineSetting {
            id: machine.into(),
            name: machine.into(),
            kind: "cloud".into(),
            ssh: String::new(),
            cloud: Some(cloud),
        }],
        ..Default::default()
    });
    machines.with_server(machine, |server| {
        let followed = server.followed.entry("t1".into()).or_default();
        followed.history = Some(HistoryRead::Kept);
        followed.gateway_last = 2;
        followed.take_page(vec![(1, 1, said("One")), (2, 2, said("Two"))], false, false);
    });
    machines
}

fn said(text: &str) -> WbEvent {
    serde_json::from_value(json!({"kind": "user", "text": text})).expect("an event")
}

pub(in super::super) fn connect(machines: &Machines) -> (Client, MemoryServer) {
    let (transport, connections) = pair();
    let config = Config::new("test", "1", "t".to_owned());
    let (client, driver) = Client::new(config, transport, TokioRuntime::default());
    drop(nexus_task::spawn(driver.run()));
    let core = client.clone();
    machines.set_core(Arc::new(move || Some(core.clone())));
    (client, connections)
}

/// The client's next connection, up.
pub(in super::super) async fn greeted(connections: &mut MemoryServer) -> ServerSide {
    greeted_with(connections, &json!(["sessions", "terminals"])).await
}

/// The client's next connection, up, to a server with these `features`.
pub(in super::super) async fn greeted_with(connections: &mut MemoryServer, features: &Value) -> ServerSide {
    let mut side = connections.next().await.expect("a connection");
    side.receive().await.expect("the client's hello");
    let hello = json!({"hello": {
        "protocol": 2, "server": {"kind": "gateway", "version": "1", "connection": "co_1"},
        "features": features, "auth": null, "now": "2026-12-22T07:00:00Z",
        "limits": {
            "frameBytes": 100_000, "pingIntervalMs": 20000, "quietTimeoutMs": 45000, "reconnectBaseMs": 1,
            "reconnectMaxMs": 1, "terminalWriteBytes": 4,
        },
    }});
    side.send(Incoming::Text(hello.to_string()));
    side
}

/// The server's side, once it took the watch from event `after`.
pub(in super::super) async fn watched(connections: &mut MemoryServer, after: u64) -> ServerSide {
    let side = greeted(connections).await;
    watching(side, after).await
}

/// `watched`, on a connection that is up.
pub(in super::super) async fn watching(mut side: ServerSide, after: u64) -> ServerSide {
    let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    assert_eq!(call["call"], "watchSession");
    assert_eq!(call["args"], json!({"session": "cs_1", "after": after}));
    side.send(Incoming::Text(
        json!({"id": call["id"], "ok": {"sub": 1, "head": after}}).to_string(),
    ));
    side
}

pub(in super::super) fn push(side: &ServerSide, event: &str, payload: Value) {
    side.send(Incoming::Text(
        json!({"event": event, "sub": 1, "payload": payload}).to_string(),
    ));
}

fn events(side: &ServerSide, from: u64, events: &[Value]) {
    let stored = |(seq, event): (u64, &Value)| json!({"seq": seq, "at": "1970-01-01T00:00:03Z", "event": event});
    let events: Vec<Value> = (from..).zip(events).map(stored).collect();
    push(side, "sessionEvents", json!({"session": "cs_1", "events": events}));
}

pub(in super::super) fn live(side: &ServerSide, head: u64, partials: &Value) {
    let live = json!({"session": "cs_1", "head": head, "partials": partials, "prompts": [], "turn": null});
    push(side, "sessionLive", live);
}

fn held(machines: &Machines, machine: &str) -> Vec<(i64, i64, WbEvent)> {
    let read = |server: &mut super::super::Server| {
        let events = server.followed["t1"].events.iter();
        events.map(|(seq, (at, event))| (*seq, *at, event.clone())).collect()
    };
    machines.with_server(machine, read).expect("the machine")
}

fn streaming(machine: &str) -> Option<String> {
    stream::text(&DraftStore::Machine(machine.into()), "t1")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_session_goes_on_without_its_machine() {
    let machines = opened("core1");
    let (_client, mut connections) = connect(&machines);
    assert!(machines.transcript("core1", "t1", false).is_some());
    // Read again while it is followed: one subscription.
    machines.transcript("core1", "t1", false);
    let side = watched(&mut connections, 2).await;
    events(
        &side,
        3,
        &[
            json!({"kind": "user", "text": "Three"}),
            json!({"kind": "omitted", "bytes": 300_000, "reason": "Too large."}),
            json!({"kind": "fromTheFuture"}),
        ],
    );
    live(&side, 5, &json!([{"id": "m1", "text": "So "}]));
    push(
        &side,
        "sessionDelta",
        json!({"session": "cs_1", "delta": {"id": "m1", "text": "far", "offset": 3}}),
    );
    until("the text", || streaming("core1").as_deref() == Some("So far")).await;
    assert_eq!(
        held(&machines, "core1")[2..],
        [
            (3, 3000, said("Three")),
            (4, 3000, NoticeKind::Omitted.notice(OMITTED)),
            (5, 3000, WbEvent::notice(UNREADABLE)),
        ]
    );
    events(
        &side,
        6,
        &[json!({"kind": "text", "id": "m1", "text": "So far so good", "parent": null})],
    );
    until("the whole text", || held(&machines, "core1").len() == 6).await;
    assert_eq!(streaming("core1"), None);

    // The connection drops, and the session goes on from the last event.
    drop(side);
    let side = watched(&mut connections, 6).await;
    live(&side, 6, &json!([]));
    events(&side, 7, &[json!({"kind": "user", "text": "Seven"})]);
    until("the next event", || held(&machines, "core1").len() == 7).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_the_server_ends_is_left_to_the_relay() {
    let machines = opened("core2");
    let (_client, mut connections) = connect(&machines);
    machines.transcript("core2", "t1", false);
    let mut side = watched(&mut connections, 2).await;
    live(&side, 2, &json!([{"id": "m1", "text": "So far"}]));
    until("the text", || streaming("core2").is_some()).await;
    let streams =
        |on: bool| machines.with_server("core2", |server| server.followed["t1"].streams_over_core()) == Some(on);
    assert!(streams(true));
    let error = json!({"type": "permission_error", "code": "access_revoked", "message": "No access."});
    push(&side, "subscriptionEnded", json!({"error": error}));
    until("the end", || streams(false) && streaming("core2").is_none()).await;
    // What it held stays, and it does not ask again.
    let read = machines
        .transcript("core2", "t1", false)
        .expect("a page")
        .expect("a transcript");
    assert_eq!(read.blocks.len(), 2);
    let next = tokio::time::timeout(Duration::from_millis(100), side.receive()).await;
    assert!(next.is_err(), "{next:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_the_protocol_nothing_is_followed() {
    let machines = opened("core3");
    machines.set_core(Arc::new(|| None));
    assert!(machines.transcript("core3", "t1", false).is_some());
    let unasked = machines.with_server("core3", |server| matches!(server.followed["t1"].log, Log::Unasked));
    assert_eq!(unasked, Some(true));
}
