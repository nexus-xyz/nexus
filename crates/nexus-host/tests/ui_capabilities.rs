//! An agent's `request_secret` goes to a connected client that declared `secret` in its hello (the `nexus` CLI's
//! `sessions wait --interactive`), which answers it; with no such client, the call fails at once and says why.

mod common;

use std::sync::Arc;

use futures::{SinkExt, StreamExt};
use nexus_host::app_relay::{AppRelay, AppTools, Current, FileLocation, NO_SECRET_CLIENT};
use nexus_host::server::{PROTOCOL, Peer, Server, serve_socket};
use nexus_workbench::app_socket::{CALL_EVENT, REPLY_CALL};
use nexus_workbench::mcp_servers::{REPLY_WAIT, SECRET_TOOLS};
use nexus_workbench::secret_files::VALUE_FIELD;
use serde_json::{Value, json};
use tokio::io::DuplexStream;
use tokio::sync::watch;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

type Client = WebSocketStream<DuplexStream>;

/// A server's host with the app's tools, its secrets written under its folder, and a client connected over the
/// WebSocket with the hello's `capabilities`. The relay, a credential for an agent's run, and the client.
async fn connected(name: &str, capabilities: Value) -> (Arc<AppRelay>, String, Client, watch::Sender<bool>) {
    let running = common::start(name);
    let current: Current = Arc::new(|| ("gw|acme".to_string(), "me".to_string()));
    let relay = AppRelay::bind(running.hub.clone(), current).expect("bind");
    relay.write_secrets_in(FileLocation::Server(running.root.join("secret-files")));
    let host = Arc::new(nexus_host::gateway::HeadlessHost::new(
        None,
        running.root.clone(),
        running.hub.clone(),
        nexus_workbench::process::Shell::sh(),
        true,
        nexus_workbench::provider::LocalProvidersOptIn::Disabled,
    ));
    host.set_app_tools(AppTools::new(env!("CARGO_BIN_EXE_nexus-host").into(), relay.clone()));
    let server = Arc::new(Server {
        api: running.api.clone(),
        hub: running.hub.clone(),
        token: common::TOKEN.into(),
        info: running.server.info.clone(),
        local: None,
        provision: None,
        shells: None,
        runners: None,
        tools_host: Some(host),
    });
    let (client, side) = tokio::io::duplex(64 * 1024);
    let (stop, stopped) = watch::channel(false);
    nexus_task::spawn(async move {
        let ws = tokio_tungstenite::accept_async(side).await.expect("upgrade");
        serve_socket(ws, server, stopped, Peer::Local).await;
    });
    let (mut ws, _) = tokio_tungstenite::client_async("ws://local/", client)
        .await
        .expect("connect");
    let hello = json!({"hello": {"token": common::TOKEN, "protocol": PROTOCOL, "capabilities": capabilities}});
    ws.send(Message::text(hello.to_string())).await.expect("hello");
    assert!(next(&mut ws).await.get("hello").is_some(), "the host's hello");
    let credential = relay.grant("t1", "gw|acme", "ns_1", "me");
    (relay, credential, ws, stop)
}

async fn next(ws: &mut Client) -> Value {
    loop {
        match ws.next().await {
            Some(Ok(Message::Text(text))) => return serde_json::from_str(text.as_str()).expect("JSON"),
            Some(Ok(_)) => {}
            other => panic!("the host closed: {other:?}"),
        }
    }
}

/// The agent's `request_secret` on the host's socket, on a thread of its own: the host's answer.
fn ask_secret(relay: &AppRelay, credential: &str) -> std::thread::JoinHandle<Value> {
    let (address, token) = (relay.address(), credential.to_string());
    std::thread::spawn(move || {
        let request = json!({"token": token, "tools": SECRET_TOOLS, "message": {"jsonrpc": "2.0", "id": 5,
            "method": "tools/call", "params": {"name": "request_secret",
            "arguments": {"name": "Stripe key", "reason": "To deploy."}}}});
        let reply = nexus_workbench::app_socket::relay(&address, &request, REPLY_WAIT).expect("the host's reply");
        serde_json::from_str(reply.trim()).expect("JSON")
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_that_declares_secret_answers_request_secret() {
    let (relay, credential, mut ws, _stop) = connected("ui-secret", json!(["secret"])).await;
    let agent = ask_secret(&relay, &credential);
    let push = loop {
        let push = next(&mut ws).await;
        if push["event"] == CALL_EVENT {
            break push;
        }
    };
    let call = &push["payload"];
    assert_eq!((&call["thread"], &call["tools"]), (&json!("t1"), &json!(SECRET_TOOLS)));
    let reply = json!({"jsonrpc": "2.0", "id": call["message"]["id"],
        "result": {"content": [{"type": "text", "text": ""}], "isError": false},
        VALUE_FIELD: {"name": "Stripe key", "value": "sk-fixture"}});
    let answer = json!({"id": 1, "call": REPLY_CALL, "args": {"id": call["id"], "reply": reply}});
    ws.send(Message::text(answer.to_string())).await.expect("answer");
    let said = nexus_task::spawn_blocking(move || agent.join().expect("the agent"))
        .await
        .expect("joined");
    assert_eq!(said["result"]["isError"], false, "{said}");
    // The agent gets the file's path, never the value.
    assert!(!said.to_string().contains("sk-fixture"), "{said}");
    let path = said["result"]["structuredContent"]["path"]
        .as_str()
        .expect("the file's path");
    assert_eq!(std::fs::read_to_string(path).expect("the secret's file"), "sk-fixture");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_client_that_declares_secret_request_secret_says_so_at_once() {
    // Connected, but it declares nothing: the `nexus` CLI's sessions calls.
    let (relay, credential, _ws, _stop) = connected("ui-no-secret", json!([])).await;
    let started = std::time::Instant::now();
    let said = nexus_task::spawn_blocking(move || ask_secret(&relay, &credential).join().expect("the agent"))
        .await
        .expect("joined");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "it does not wait"
    );
    assert_eq!(said["result"]["isError"], true);
    assert_eq!(said["result"]["content"][0]["text"], NO_SECRET_CLIENT, "{said}");
}
