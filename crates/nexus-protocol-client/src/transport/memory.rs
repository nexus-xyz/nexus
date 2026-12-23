//! A server in the same program, with no socket: an app that runs the engine itself, or a test that plays the server.

use std::pin::Pin;
use std::task::{Context, Poll};

use futures::channel::mpsc;
use futures::{SinkExt, Stream, StreamExt};

use super::{Incoming, Socket, Transport};
use crate::marker::BoxFuture;

/// The client's side: each `open` gives the server's side a new [`ServerSide`].
#[derive(Debug, Clone)]
pub struct MemoryTransport {
    opened: mpsc::UnboundedSender<ServerSide>,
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
    sent: mpsc::UnboundedSender<Incoming>,
}

/// A transport and the server it reaches. Once the server is dropped, opening fails.
pub fn pair() -> (MemoryTransport, MemoryServer) {
    let (sender, receiver) = mpsc::unbounded();
    (MemoryTransport { opened: sender }, MemoryServer { opened: receiver })
}

impl Transport for MemoryTransport {
    fn open(&self) -> BoxFuture<Result<Socket, String>> {
        let (to_server, received) = mpsc::unbounded();
        let (sent, from_server) = mpsc::unbounded();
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
