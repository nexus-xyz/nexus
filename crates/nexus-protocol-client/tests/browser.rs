//! The client plays every conformance scenario it can (`support::scenarios`) over the browser's WebSocket, in a browser. The fake server runs beside
//! it: `scripts/browser-test.sh` starts both.
#![cfg(target_family = "wasm")]

mod support;

use nexus_protocol::conformance::play;
use nexus_protocol_client::transport::BrowserTransport;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// Where `browser-test.sh` serves the fake.
const SERVER: &str = match option_env!("NEXUS_FAKE_SERVER") {
    Some(server) => server,
    None => "ws://127.0.0.1:7431",
};

#[wasm_bindgen_test]
async fn the_client_plays_every_scenario() {
    let run = uuid::Uuid::new_v4();
    let mut failures = Vec::new();
    for scenario in &support::scenarios() {
        let transport = BrowserTransport::new(format!("{SERVER}/{run}-{}", scenario.name));
        if let Err(error) = play(scenario, &mut support::ClientTarget::new(transport)).await {
            failures.push(error);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
