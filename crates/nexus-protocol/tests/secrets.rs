//! A token stays out of `Debug`, so a message that someone logs does not hold it. On the wire it is a plain string.

use nexus_protocol::args::RefreshAuthArgs;
use nexus_protocol::envelope::ClientFrame;
use nexus_protocol::mcp_servers::ChangeMcpServerArgs;
use serde_json::{Value, json};

const TOKEN: &str = "nxs_secret";

fn frame(value: Value) -> ClientFrame {
    serde_json::from_value(value).expect("a client frame")
}

#[test]
fn debug_never_prints_a_token() {
    let hello = frame(json!({"hello": {"protocol": 2, "token": TOKEN, "features": []}}));
    let refresh = frame(json!({"id": 1, "call": "refreshAuth", "args": {"token": TOKEN}}));
    let args = RefreshAuthArgs { token: TOKEN.into() };
    let server = json!({"name": "db", "runs": {"kind": "command", "command": "db"}, "secrets": [{"name": "KEY", "value": TOKEN}]});
    let change = json!({"change": {"kind": "add", "server": server}, "idempotencyKey": "k"});
    let server = frame(json!({"id": 1, "call": "changeMcpServer", "args": change}));
    let change: ChangeMcpServerArgs = serde_json::from_value(change).expect("a change");
    for printed in [
        format!("{hello:?}"),
        format!("{refresh:?}"),
        format!("{args:?}"),
        format!("{server:?}"),
        format!("{change:?}"),
    ] {
        assert!(!printed.contains(TOKEN), "{printed}");
    }
}

#[test]
fn a_token_is_a_string_on_the_wire() {
    let hello = json!({"hello": {"protocol": 2, "token": TOKEN, "features": []}});
    assert_eq!(serde_json::to_value(frame(hello.clone())).expect("json"), hello);
}
