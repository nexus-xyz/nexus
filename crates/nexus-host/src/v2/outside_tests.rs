//! Another program of the person's on version 2 ([`crate::outside`]): what the outside token opens, and that turning
//! the switch off ends its connection.

use nexus_protocol::conformance::{AsyncTarget, Received};
use serde_json::json;

use super::conformance_tests::on_a_still_clock;
use super::engine_settings_tests::service_with;
use super::watch_tests::{call, frame};
use crate::server::Peer;

const OUTSIDE: &str = "outside-token-of-the-fixture-0123456789";

#[test]
fn the_outside_token_opens_the_sessions_and_nothing_else() {
    on_a_still_clock(async {
        let mut host = service_with(&["mine"]).await;
        host.peer = Peer::Local;

        // Off: the outside token is no token.
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": OUTSIDE}})).await;
        assert_eq!(frame(&mut host).await["error"]["code"], "invalid_token");

        host.server.outside.set(Some(OUTSIDE.into()));
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": OUTSIDE}})).await;
        assert!(frame(&mut host).await["hello"].is_object());
        let shown = call(&mut host, "getSession", json!({"session": "mine"})).await;
        assert_eq!(shown["ok"]["row"]["id"], "mine", "{shown}");
        // What only the person's own app does.
        for name in [
            "signInEngine",
            "signOutEngine",
            "getEngineSettings",
            "updateEngine",
            "deleteSession",
        ] {
            let refused = call(&mut host, name, json!({"session": "mine"})).await;
            assert_eq!(refused["error"]["code"], "owner_only", "{name}: {refused}");
        }

        // Off again: the connection ends.
        host.server.outside.set(None);
        let ended = host.receive().await;
        assert!(matches!(ended, Received::Closed(1008)), "{ended:?}");
    });
}
