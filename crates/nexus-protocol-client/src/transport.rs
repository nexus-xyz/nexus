//! Sockets. A transport opens one to its server, and the client moves whole text frames over it.

#[cfg(target_family = "wasm")]
mod browser;
mod memory;
#[cfg(not(target_family = "wasm"))]
mod tokio;

use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};

use futures::{Sink, Stream};

use crate::marker::{BoxFuture, MaybeSend};

#[cfg(target_family = "wasm")]
pub use self::browser::BrowserTransport;
pub use self::memory::{MemoryServer, MemoryTransport, ServerSide, pair, pair_that_answers_pings};
#[cfg(unix)]
pub use self::tokio::UnixTransport;
#[cfg(not(target_family = "wasm"))]
pub use self::tokio::{TokioTransport, over};

/// Opens sockets to one server.
pub trait Transport: MaybeSend + 'static {
    /// Opens a new socket. The error is for a log.
    fn open(&self) -> BoxFuture<Result<Socket, String>>;
}

/// What a socket gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    Text(String),
    /// Something that carries no message, such as a WebSocket ping: the server is there.
    Activity,
    /// The end. The close code, when the server sent one.
    Closed(Option<u16>),
}

trait Outgoing: Sink<String, Error = String> + MaybeSend {}
impl<T: Sink<String, Error = String> + MaybeSend> Outgoing for T {}

trait Frames: Stream<Item = Incoming> + MaybeSend {}
impl<T: Stream<Item = Incoming> + MaybeSend> Frames for T {}

/// An open socket. Dropping it closes the connection.
pub struct Socket {
    outgoing: Pin<Box<dyn Outgoing>>,
    frames: Pin<Box<dyn Frames>>,
    /// Sending failed. The close, with its code, still comes from `frames`.
    broken: bool,
}

impl Socket {
    pub fn new(
        outgoing: impl Sink<String, Error = String> + MaybeSend + 'static,
        frames: impl Stream<Item = Incoming> + MaybeSend + 'static,
    ) -> Self {
        Socket {
            outgoing: Box::pin(outgoing),
            frames: Box::pin(frames),
            broken: false,
        }
    }

    /// Sends what `outbox` holds as fast as the socket takes it, and gives the next thing that arrives. Both sides
    /// move at once, so a slow send never holds up what the server says.
    pub fn poll(&mut self, cx: &mut Context<'_>, outbox: &mut VecDeque<String>) -> Poll<Option<Incoming>> {
        let _ = self.poll_send(cx, outbox);
        self.frames.as_mut().poll_next(cx)
    }

    /// Sends what `outbox` holds, then closes with 1000.
    pub fn poll_close(&mut self, cx: &mut Context<'_>, outbox: &mut VecDeque<String>) -> Poll<()> {
        std::task::ready!(self.poll_send(cx, outbox));
        self.outgoing.as_mut().poll_close(cx).map(drop)
    }

    fn poll_send(&mut self, cx: &mut Context<'_>, outbox: &mut VecDeque<String>) -> Poll<()> {
        while !self.broken && !outbox.is_empty() {
            let sent = std::task::ready!(self.outgoing.as_mut().poll_ready(cx)).and_then(|()| {
                outbox
                    .pop_front()
                    .map_or(Ok(()), |frame| self.outgoing.as_mut().start_send(frame))
            });
            self.broken = sent.is_err();
        }
        if !self.broken {
            let flushed = std::task::ready!(self.outgoing.as_mut().poll_flush(cx));
            self.broken = flushed.is_err();
        }
        Poll::Ready(())
    }
}
