//! The client on GPUI's own executor in a browser, over the browser's WebSocket. The fake server runs beside it:
//! `crates/nexus-protocol-client/scripts/browser-test.sh` starts both.
#![cfg(target_family = "wasm")]

use std::collections::VecDeque;
use std::sync::Arc;

use futures::StreamExt as _;
use gpui_kit::web::WebDispatcher;
use gpui_kit::{BackgroundExecutor, ForegroundExecutor, PlatformDispatcher};
use nexus_desktop_protocol::GpuiRuntime;
use nexus_protocol::session::SessionPush;
use nexus_protocol::wire::Seq;
use nexus_protocol_client::transport::{BrowserTransport, Incoming, Transport as _};
use nexus_protocol_client::{Client, Config, Watch, WatchItem};
use serde_json::{Value, json};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// Where `browser-test.sh` serves the fake.
const SERVER: &str = match option_env!("NEXUS_FAKE_SERVER") {
    Some(server) => server,
    None => "ws://127.0.0.1:7431",
};

/// The page's executors, as GPUI's web platform makes them.
fn executors() -> (BackgroundExecutor, ForegroundExecutor) {
    let window = web_sys::window().expect("a page");
    let dispatcher: Arc<dyn PlatformDispatcher> = Arc::new(WebDispatcher::new(window, false));
    (
        BackgroundExecutor::new(Arc::clone(&dispatcher)),
        ForegroundExecutor::new(dispatcher),
    )
}

/// Drives the fake at `path` from beside the client's connection. Gives back once the fake did it.
async fn act(path: &str, test: Value) {
    let mut socket = BrowserTransport::new(format!("{SERVER}/{path}/test"))
        .open()
        .await
        .expect("the fake server runs");
    let mut outbox = VecDeque::from([json!({ "test": test }).to_string()]);
    let answer = std::future::poll_fn(|cx| socket.poll(cx, &mut outbox)).await;
    assert_eq!(answer, Some(Incoming::Text("{}".to_owned())));
}

async fn next(watch: &mut Watch<SessionPush>) -> WatchItem<SessionPush> {
    watch.next().await.expect("the subscription goes on")
}

async fn seqs(watch: &mut Watch<SessionPush>) -> Vec<u64> {
    match next(watch).await {
        WatchItem::Push(SessionPush::Events(page)) => page.events.iter().map(|event| event.seq.0).collect(),
        other => panic!("expected events, got {other:?}"),
    }
}

#[wasm_bindgen_test]
async fn the_client_lives_on_gpuis_executor() {
    let path = Client::new_key();
    let row = json!({
        "id": "cs_a", "kind": "code", "title": "A", "state": "stopped", "busy": false, "openPrompts": 0, "queued": 0,
        "where": {"kind": "cloud", "machine": "cm_1"}, "org": "org_1", "project": null, "agent": "claude",
        "model": null, "parent": null, "archived": false, "createdAt": "2026-12-21T06:30:00Z",
        "updatedAt": "2026-12-21T06:59:00Z",
    });
    let event = |text: &str| json!({"kind": "user", "text": text});
    act(
        &path,
        json!({"setup": {"sessions": [{"row": row, "events": [event("Hi")]}]}}),
    )
    .await;

    let (background, foreground) = executors();
    let config = Config::new("test", "1", "t".to_owned());
    let transport = BrowserTransport::new(format!("{SERVER}/{path}"));
    let (client, driver) = Client::new(config, transport, GpuiRuntime::new(background));
    foreground.spawn(driver.run()).detach();

    let mut watch = client.watch_session("cs_a", Seq(0));
    assert!(matches!(next(&mut watch).await, WatchItem::Started { .. }));
    assert_eq!(seqs(&mut watch).await, [1]);
    assert!(matches!(next(&mut watch).await, WatchItem::Push(SessionPush::Live(_))));

    // The server restarts. GPUI's timer ends the wait, and the session goes on after its last event.
    act(&path, json!({"close": 1012})).await;
    act(&path, json!({"emit": {"session": "cs_a", "event": event("Again")}})).await;
    let WatchItem::Started { after, .. } = next(&mut watch).await else {
        panic!("expected the client to watch again");
    };
    assert_eq!(after, Seq(1));
    assert_eq!(seqs(&mut watch).await, [2]);
}
