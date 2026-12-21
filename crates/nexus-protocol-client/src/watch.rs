//! A subscription as the app holds it: a stream that goes on through reconnects.

use std::pin::Pin;
use std::task::{Context, Poll};

use futures::Stream;
use futures::channel::mpsc;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::wire::Seq;

use crate::connection::{Command, WatchKey};

/// What a subscription gives. `P` is the push's type.
#[derive(Debug, Clone, PartialEq)]
pub enum WatchItem<P> {
    /// The server took the watch, the first time or again after a drop. A session goes on after `after`, up to `head`
    /// for its stored events. A list starts from its first page.
    Started {
        after: Seq,
        head: Seq,
    },
    Push(P),
    /// The server has fewer events than the app (`seq_ahead`). Drop the copy of the session: it starts from 0.
    Restarted(Box<ErrorObject>),
    /// The last item: the server refused the watch or ended it. Do not watch again unless the person asks.
    Ended(Box<ErrorObject>),
}

/// A live subscription. It ends when dropped: the client tells the server.
#[derive(Debug)]
pub struct Watch<P> {
    pub(crate) items: mpsc::UnboundedReceiver<WatchItem<P>>,
    pub(crate) _alive: Unwatch,
}

impl<P> Stream for Watch<P> {
    type Item = WatchItem<P>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.items).poll_next(cx)
    }
}

/// Ends the subscription when the app drops its [`Watch`].
#[derive(Debug)]
pub(crate) struct Unwatch {
    pub key: WatchKey,
    pub commands: mpsc::UnboundedSender<Command>,
}

impl Drop for Unwatch {
    fn drop(&mut self) {
        // The driver is gone: nothing to end.
        let _ = self.commands.unbounded_send(Command::Unwatch(self.key));
    }
}
