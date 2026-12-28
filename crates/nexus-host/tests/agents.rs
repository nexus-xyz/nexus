//! The service on a person's computer reads its agents (docs/protocol, "Agents"): a process of its own, as an app
//! starts it, asks the stand-ins `claude` and `codex`, and tells a client on its socket. No network.

// Over the service's Unix socket.
#![cfg(unix)]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use nexus_workbench::process;
use serde_json::{Value, json};
use tokio::net::UnixStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

/// How long a step may take on a busy machine.
const COMES: Duration = Duration::from_secs(90);

type Socket = WebSocketStream<UnixStream>;

async fn frame(socket: &mut Socket) -> Value {
    loop {
        let message = tokio::time::timeout(COMES, socket.next())
            .await
            .expect("a frame in time");
        if let Message::Text(text) = message.expect("the connection is open").expect("a frame") {
            return serde_json::from_str(&text).expect("JSON");
        }
    }
}

async fn send(socket: &mut Socket, frame: Value) {
    socket.send(Message::text(frame.to_string())).await.expect("sent");
}

async fn connected(root: &Path) -> Socket {
    let opened = async {
        loop {
            if let Ok(stream) = UnixStream::connect(root.join("s.sock")).await {
                return stream;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let stream = tokio::time::timeout(COMES, opened).await.expect("the service listens");
    let (mut socket, _) = tokio_tungstenite::client_async("ws://service/", stream)
        .await
        .expect("a WebSocket");
    let token = std::fs::read_to_string(root.join("data").join("token")).expect("the service's token");
    send(&mut socket, json!({"hello": {"protocol": 2, "token": token.trim()}})).await;
    assert!(frame(&mut socket).await["hello"].is_object());
    socket
}

#[tokio::test]
async fn the_service_asks_its_agents_and_tells_the_app() {
    let root = tempfile::tempdir().expect("a folder");
    let root = root.path();
    for folder in ["home", "data", "memory"] {
        std::fs::create_dir(root.join(folder)).expect("a folder");
    }
    let mut service = process::async_command(env!("CARGO_BIN_EXE_nexus-host"))
        .args(["local", "--idle-exit", "300", "--data"])
        .arg(root.join("data"))
        .arg("--socket")
        .arg(root.join("s.sock"))
        .env_clear()
        .env("HOME", root.join("home"))
        // No login shell to ask for `PATH`.
        .env("SHELL", "")
        .env("PATH", "/usr/bin:/bin")
        .env("NEXUS_CLAUDE_BIN", env!("CARGO_BIN_EXE_fake-claude"))
        .env("FAKE_CLAUDE_DIR", root.join("memory"))
        .env("FAKE_CLAUDE_AUTH_STATUS", r#"{"loggedIn": false}"#)
        .env("NEXUS_CODEX_BIN", env!("CARGO_BIN_EXE_fake-codex"))
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("the service");
    let mut app = connected(root).await;
    send(&mut app, json!({"id": 1, "call": "watchAgents", "args": {}})).await;
    assert_eq!(frame(&mut app).await["ok"]["sub"], 1);

    let agents = loop {
        let agents = frame(&mut app).await["payload"]["agents"].take();
        let all = agents.as_array().expect("the agents");
        if all.iter().all(|agent| agent["checkedAt"].is_string()) {
            break agents;
        }
    };
    let named = |name: &str| {
        let all = agents.as_array().expect("the agents");
        all.iter().find(|agent| agent["agent"] == name).expect("the agent")
    };
    let codex = named("codex");
    assert_eq!(codex["install"]["state"], "installed");
    let own = &codex["accounts"][0];
    assert_eq!((&own["id"], &own["state"]), (&json!(""), &json!("signedIn")), "{codex}");
    assert_eq!(own["email"], "current@example.test");
    assert_eq!(own["limits"][0]["usedPercent"], 9, "{codex}");
    assert!(!agents.to_string().contains("SECRET"), "{agents}");

    let claude = named("claude");
    assert_eq!(claude["install"]["state"], "installed");
    assert_eq!(claude["accounts"][0]["state"], "signedOut", "{claude}");

    service.kill().await.expect("the service ends");
}
