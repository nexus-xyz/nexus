//! The fake server on a loopback WebSocket, for a client that needs a real socket, such as one in a browser.
//!
//! Each address path is its own fake: `ws://127.0.0.1:<port>/<any name>`. A path keeps its state when the client
//! connects again, and serves one connection at a time, the newest.
//!
//! A test drives the fake with `{"test": …}` frames, on the client's own connection or on `/<name>/test`, which takes
//! nothing else: `setup`, `advance`, `emit`, `emitDelta`, `pause` and `resume` as in a scenario's steps, and
//! `{"close": 1012}` to end the client's connection with a code. `{"sync": n}` answers `{"synced": n}` after every frame
//! the fake has for the client by then, so a test knows that nothing more comes. `/scenarios` sends every conformance scenario in one
//! frame, for a test that cannot read files.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures::{SinkExt, StreamExt};
use nexus_protocol::conformance::{Received, Setup, Target, load_dir};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::{WebSocketStream, accept_hdr_async};

use crate::FakeServer;

type Socket = WebSocketStream<TcpStream>;

/// One path's fake.
struct Host {
    state: Mutex<State>,
    /// Counts what tests did, so the open connection looks for new frames.
    acted: watch::Sender<u64>,
}

struct State {
    fake: FakeServer,
    /// The newest connection. An older one stops when it sees another number.
    connection: u64,
    close: Option<u16>,
    sync: Option<Value>,
}

/// Serves until the task is dropped.
pub async fn serve(listener: TcpListener) {
    let mut hosts: BTreeMap<String, Arc<Host>> = BTreeMap::new();
    while let Ok((stream, _)) = listener.accept().await {
        let mut path = String::new();
        #[expect(clippy::result_large_err, reason = "tungstenite fixes the callback's error type")]
        let read_path = |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
            path = request.uri().path().trim_matches('/').to_owned();
            Ok(response)
        };
        let Ok(socket) = accept_hdr_async(stream, read_path).await else {
            continue;
        };
        if path == "scenarios" {
            nexus_task::spawn(send_scenarios(socket));
            continue;
        }
        let (name, test) = path
            .strip_suffix("/test")
            .map_or((path.as_str(), false), |name| (name, true));
        let host = hosts.entry(name.to_owned()).or_insert_with(|| Arc::new(Host::new()));
        let host = Arc::clone(host);
        if test {
            nexus_task::spawn(async move { host.take_tests(socket).await });
        } else {
            nexus_task::spawn(async move { host.connection(socket).await });
        }
    }
}

async fn send_scenarios(mut socket: Socket) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nexus-protocol/conformance");
    let text = load_dir(&dir).and_then(|all| serde_json::to_string(&all).map_err(|error| error.to_string()));
    let _ = socket.send(Message::text(text.unwrap_or_else(|error| error))).await;
    let _ = socket.close(None).await;
}

impl Host {
    fn new() -> Self {
        Host {
            state: Mutex::new(State {
                fake: FakeServer::new(),
                connection: 0,
                close: None,
                sync: None,
            }),
            acted: watch::Sender::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn connection(&self, mut socket: Socket) {
        let mut acted = self.acted.subscribe();
        let connection = {
            let mut state = self.lock();
            state.fake.connect();
            state.close = None;
            state.connection += 1;
            state.connection
        };
        self.acted.send_modify(|count| *count += 1);
        loop {
            let (frames, close) = {
                let mut state = self.lock();
                if state.connection != connection {
                    return;
                }
                let mut frames = Vec::new();
                let mut close = state.close.take();
                while close.is_none() {
                    match state.fake.receive() {
                        Received::Frame(frame) => frames.push(frame),
                        Received::Closed(code) => close = Some(code),
                        Received::Quiet => break,
                    }
                }
                frames.extend(state.sync.take().map(|sync| json!({"synced": sync})));
                (frames, close)
            };
            for frame in frames {
                if socket.send(Message::text(frame.to_string())).await.is_err() {
                    return;
                }
            }
            if let Some(code) = close {
                let frame = CloseFrame {
                    code: code.into(),
                    reason: "".into(),
                };
                let _ = socket.close(Some(frame)).await;
                // The close is done when the client answers it.
                while let Some(Ok(_)) = socket.next().await {}
                return;
            }
            tokio::select! {
                message = socket.next() => match message {
                    Some(Ok(Message::Text(text))) => self.take(&text),
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                    Some(Ok(_)) => {}
                },
                _ = acted.changed() => {}
            }
        }
    }

    async fn take_tests(&self, mut socket: Socket) {
        while let Some(Ok(message)) = socket.next().await {
            if let Message::Text(text) = message {
                self.take(&text);
                // The answer says the fake did it.
                let _ = socket.send(Message::text("{}")).await;
            }
        }
    }

    fn take(&self, text: &str) {
        let Ok(frame) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let mut state = self.lock();
        let Some(test) = frame.get("test").and_then(Value::as_object) else {
            return state.fake.send(frame);
        };
        for (action, value) in test {
            match action.as_str() {
                "setup" => {
                    let setup: Setup = serde_json::from_value(value.clone()).unwrap_or_default();
                    state.fake.setup(&setup);
                }
                "advance" => state.fake.advance(value.as_u64().unwrap_or_default()),
                "emit" => state.fake.emit(value),
                "emitDelta" => state.fake.emit_delta(value),
                "pause" => state.fake.pause(),
                "resume" => state.fake.resume(),
                "sync" => state.sync = Some(value.clone()),
                "close" => state.close = value.as_u64().and_then(|code| u16::try_from(code).ok()),
                _ => {}
            }
        }
        drop(state);
        self.acted.send_modify(|count| *count += 1);
    }
}
