//! The client plays every conformance scenario over the browser's WebSocket, in a browser. The fake server runs beside
//! it: `scripts/browser-test.sh` starts both.
#![cfg(target_family = "wasm")]

mod support;

use futures::StreamExt;
use nexus_protocol::conformance::{Scenario, play};
use nexus_protocol_client::transport::{BrowserTransport, Incoming, Transport};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// Where `browser-test.sh` serves the fake.
const SERVER: &str = match option_env!("NEXUS_FAKE_SERVER") {
    Some(server) => server,
    None => "ws://127.0.0.1:7431",
};

#[wasm_bindgen_test]
async fn the_client_plays_every_scenario() {
    let scenarios = scenarios().await;
    assert!(scenarios.len() >= 15, "only {} scenarios", scenarios.len());
    let run = uuid::Uuid::new_v4();
    let mut failures = Vec::new();
    for scenario in &scenarios {
        let transport = BrowserTransport::new(format!("{SERVER}/{run}-{}", scenario.name));
        if let Err(error) = play(scenario, &mut support::ClientTarget::new(transport)).await {
            failures.push(error);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A browser reads no files, so the server sends them.
async fn scenarios() -> Vec<Scenario> {
    let mut socket = BrowserTransport::new(format!("{SERVER}/scenarios"))
        .open()
        .await
        .expect("the fake server runs");
    let mut outbox = Default::default();
    let first = futures::stream::poll_fn(move |cx| socket.poll(cx, &mut outbox))
        .next()
        .await;
    let Some(Incoming::Text(text)) = first else {
        panic!("expected the scenarios, got {first:?}");
    };
    serde_json::from_str(&text).expect("scenarios")
}
