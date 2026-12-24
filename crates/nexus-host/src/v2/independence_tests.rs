//! The independence test (docs/protocol, Testing): one app leaves while the agent works, and a client in TypeScript,
//! in its own process and with none of our Rust code, takes the session over from the host's real port.

use std::process::Stdio;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use nexus_protocol::conformance::{AsyncTarget, Setup};
use nexus_workbench::event::WbEvent;
use nexus_workbench::process;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader, Lines};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, ChildStdout};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;

use super::conformance_tests::Host;

const TOKEN: &str = "the-token";
const SESSION: &str = "th_1";
/// How long a step may take on a busy machine.
const COMES: Duration = Duration::from_secs(60);

fn event(value: Value) -> WbEvent {
    serde_json::from_value(value).expect("an event")
}

/// The second app's process.
struct Second {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Second {
    fn follows(address: &str) -> Second {
        let scripts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/kit/scripts");
        let mut child = process::async_command("node")
            .current_dir(scripts)
            .args([
                "--experimental-transform-types",
                "--import",
                "./run-ts.mjs",
                "second-client.ts",
                SESSION,
            ])
            .env("NEXUS_CORE_URL", address)
            .env("NEXUS_CORE_TOKEN", TOKEN)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("Node 22.15 or later");
        let lines = BufReader::new(child.stdout.take().expect("its output")).lines();
        Second { child, lines }
    }

    /// Its next line that `is`.
    async fn says(&mut self, what: &str, is: impl Fn(&Value) -> bool) -> Value {
        let next = async {
            while let Some(line) = self.lines.next_line().await.expect("its output") {
                let line = serde_json::from_str(&line).expect("JSON");
                if is(&line) {
                    return Some(line);
                }
            }
            None
        };
        if let Ok(Some(line)) = tokio::time::timeout(COMES, next).await {
            return line;
        }
        let _ = self.child.start_kill();
        let mut error = String::new();
        let mut stderr = self.child.stderr.take().expect("its errors");
        let _ = stderr.read_to_string(&mut error).await;
        panic!("the second client never said {what}: {error}");
    }
}

/// An app that sees `text` stream, then drops its connection.
async fn sees_and_leaves(address: &str, text: &str) {
    let port = address.trim_start_matches("ws://").trim_end_matches('/');
    let stream = TcpStream::connect(port).await.expect("the port");
    let (mut app, _) = tokio_tungstenite::client_async(address, stream)
        .await
        .expect("a socket");
    for frame in [
        json!({"hello": {"protocol": 2, "token": TOKEN}}),
        json!({"id": 1, "call": "watchSession", "args": {"session": SESSION, "after": 0}}),
    ] {
        app.send(Message::text(frame.to_string())).await.expect("sent");
    }
    let seen = async {
        while let Some(Ok(message)) = app.next().await {
            if message.to_string().contains(text) {
                return;
            }
        }
        panic!("the host closed the first app");
    };
    tokio::time::timeout(COMES, seen).await.expect("the text");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_typescript_client_takes_over_a_session_that_another_app_left() {
    let mut host = Host::new(TOKEN);
    let setup: Setup = serde_json::from_value(json!({ "sessions": [{
        "row": {"id": SESSION, "title": "Fix it", "parent": null, "createdAt": "2026-12-21T06:30:00Z",
            "updatedAt": "2026-12-21T06:59:00Z"},
        "events": [{"kind": "user", "text": "Fix it"}, {"kind": "turnStart", "turnId": "tu_1"}],
    }]}))
    .expect("a setup");
    host.setup(&setup).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = format!("ws://{}/", listener.local_addr().expect("its address"));
    let (_running, stop) = watch::channel(false);
    let server = host.server.clone();
    nexus_task::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            nexus_task::spawn(crate::server::connection(stream, server.clone(), stop.clone()));
        }
    });
    let agent = host.sessions.get_mut(SESSION).expect("the session");

    // The first app sees the agent write, and leaves.
    agent.streams("m_1", None, "Looking 😀").expect("streamed");
    sees_and_leaves(&address, "Looking 😀").await;

    // The second app has the text so far, and then each piece.
    let mut second = Second::follows(&address);
    let shows = |text: &'static str| move |line: &Value| line["partials"]["m_1"] == text;
    second.says("the text so far", shows("Looking 😀")).await;
    agent.streams("m_1", None, "Looking 😀 at the tests").expect("streamed");
    second
        .says("the text that followed", shows("Looking 😀 at the tests"))
        .await;

    // It answers the prompt, and the agent hears that once.
    agent
        .does(event(json!({
            "kind": "approval", "requestId": "rq_1", "toolUseId": "t_1", "tool": "Bash",
            "input": {"command": "npm test"}, "description": null, "suggestions": [],
        })))
        .expect("asked");
    let answered = second.says("its answer", |line| line["kind"] == "answered").await;
    assert_eq!(answered["summary"], "Run `npm test`");
    let mut told = Vec::new();
    let heard = async {
        while told.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
            told = agent.told();
        }
    };
    tokio::time::timeout(COMES, heard).await.expect("the agent hears it");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("rq_1") && told[0].contains("allow"), "{told:?}");

    // The turn ends with an answer of more than one page. A page may not cut the emoji in two.
    let answer = format!("{}😀{}", "a".repeat(99_999), "b".repeat(20_000));
    for done in [
        json!({"kind": "text", "id": "m_1", "text": answer, "parent": null}),
        json!({"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": 0.25, "durationMs": 1000,
            "error": null}),
    ] {
        agent.does(event(done)).expect("stored");
    }
    let done = second.says("the result", |line| line["kind"] == "done").await;
    assert_eq!(done["seqs"], json!([1, 2, 3, 4, 5, 6]), "each event once");
    assert_eq!(done["prompts"], 0);
    assert_eq!(done["turn"]["state"], "done");
    assert_eq!(done["turn"]["result"]["costUsd"], 0.25);
    assert!(done["text"] == answer.as_str(), "the text of the events");
    assert!(
        done["turn"]["result"]["text"] == answer.as_str(),
        "the turn's whole text"
    );
    let ended = tokio::time::timeout(COMES, second.child.wait()).await;
    assert!(ended.expect("it ends by itself").expect("its status").success());
}
