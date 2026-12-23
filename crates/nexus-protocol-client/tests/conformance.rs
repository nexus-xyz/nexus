//! The client plays every conformance scenario it can (`support::scenarios`) over tokio's WebSocket, against the fake server.
#![cfg(not(target_family = "wasm"))]

mod support;

use nexus_protocol::conformance::play;
use nexus_protocol_client::transport::TokioTransport;

#[tokio::test]
async fn the_client_plays_every_scenario() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = listener.local_addr().expect("an address");
    nexus_task::spawn(nexus_protocol_fake::serve::serve(listener));

    let mut failures = Vec::new();
    for scenario in &support::scenarios() {
        let transport = TokioTransport::new(format!("ws://{address}/{}", scenario.name)).expect("a loopback address");
        if let Err(error) = play(scenario, &mut support::ClientTarget::new(transport)).await {
            failures.push(error);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
