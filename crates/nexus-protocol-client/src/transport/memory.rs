//! A server in the same program, with no socket: an app that runs the engine itself, or a test that plays the server.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use futures::channel::mpsc;
use futures::{SinkExt, Stream, StreamExt, stream};
use serde_json::{Value, json};

use super::{Incoming, Socket, Transport};
use crate::marker::BoxFuture;

/// The client's side: each `open` gives the server's side a new [`ServerSide`].
#[derive(Debug, Clone)]
pub struct MemoryTransport {
    opened: mpsc::UnboundedSender<ServerSide>,
    answers_pings: bool,
}

/// The server: a stream of the connections the client opens.
#[derive(Debug)]
pub struct MemoryServer {
    opened: mpsc::UnboundedReceiver<ServerSide>,
}

/// The server's end of one connection. Dropping it drops the connection without a close code.
#[derive(Debug)]
pub struct ServerSide {
    received: mpsc::UnboundedReceiver<String>,
    /// The one that keeps the connection open.
    sent: Arc<mpsc::UnboundedSender<Incoming>>,
}

/// A transport and the server it reaches. Once the server is dropped, opening fails.
pub fn pair() -> (MemoryTransport, MemoryServer) {
    let (opened, receiver) = mpsc::unbounded();
    let transport = MemoryTransport {
        opened,
        answers_pings: false,
    };
    (transport, MemoryServer { opened: receiver })
}

/// As [`pair`], but each `ping` has its answer at once and never reaches the server. A real server answers one beside
/// its other calls. A test that plays a server on a real clock needs the same: on a slow machine the client asks.
pub fn pair_that_answers_pings() -> (MemoryTransport, MemoryServer) {
    let (mut transport, server) = pair();
    transport.answers_pings = true;
    (transport, server)
}

/// The answer to `frame`, if it is a `ping`.
fn pong(frame: &str) -> Option<Incoming> {
    let call: Value = serde_json::from_str(frame).ok()?;
    let answer = json!({"id": call["id"], "ok": {"now": "2026-12-21T07:00:00Z"}});
    (call["call"] == "ping").then(|| Incoming::Text(answer.to_string()))
}

impl Transport for MemoryTransport {
    fn open(&self) -> BoxFuture<Result<Socket, String>> {
        let (to_server, received) = mpsc::unbounded();
        let (sent, from_server) = mpsc::unbounded();
        let sent = Arc::new(sent);
        let pongs = self.answers_pings.then(|| Arc::downgrade(&sent));
        let to_server = to_server.with_flat_map(move |frame: String| {
            let pong = pongs.as_ref().and_then(|pongs| Some((pongs.upgrade()?, pong(&frame)?)));
            let passed = pong.is_none().then_some(Ok(frame));
            if let Some((server, pong)) = pong {
                let _ = server.unbounded_send(pong);
            }
            stream::iter(passed)
        });
        let opened = self
            .opened
            .unbounded_send(ServerSide { received, sent })
            .map_err(|_| "the server is gone".to_owned())
            .map(|()| Socket::new(to_server.sink_map_err(|error| error.to_string()), from_server));
        Box::pin(std::future::ready(opened))
    }
}

impl Stream for MemoryServer {
    type Item = ServerSide;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<ServerSide>> {
        self.opened.poll_next_unpin(cx)
    }
}

impl ServerSide {
    /// The client's next frame. `None` once the client closed.
    pub async fn receive(&mut self) -> Option<String> {
        self.received.next().await
    }

    /// The client's next frame, if one is here already.
    pub fn try_receive(&mut self) -> Option<String> {
        self.received.try_recv().ok()
    }

    /// The client's frames, and the way to answer them, for a server that reads and writes at once. The frames end
    /// once the client closed.
    pub fn split(
        self,
    ) -> (
        impl Stream<Item = String> + Send + use<>,
        impl Fn(Incoming) + Send + use<>,
    ) {
        let ServerSide { received, sent } = self;
        let answer = move |incoming| {
            let _ = sent.unbounded_send(incoming);
        };
        (received, answer)
    }

    pub fn send(&self, incoming: Incoming) {
        // The client dropped its side: nothing to tell.
        let _ = self.sent.unbounded_send(incoming);
    }
}
