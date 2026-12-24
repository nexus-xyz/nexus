//! A subscription as the app holds it: a stream that goes on through reconnects.

use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, ready};

use futures::Stream;
use futures::channel::mpsc;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::parts::Part;
use nexus_protocol::wire::Seq;

use crate::connection::{Command, WatchKey};

/// What a subscription gives. `P` is the push's type.
#[derive(Debug, Clone, PartialEq)]
pub enum WatchItem<P> {
    /// The server took the watch, the first time or again after a drop. A session goes on after `after`, up to `head`
    /// for its stored events. A list starts from its first page. A terminal's numbers are its byte cursors.
    Started {
        after: Seq,
        head: Seq,
        /// A session that starts with its last turns ([`Client::watch_last_part`](crate::Client::watch_last_part)): what
        /// comes before `after` is not here. None: the app has it all, or it said where to start.
        part: Option<Part>,
    },
    Push(P),
    /// The server has fewer events than the app (`seq_ahead`), or fewer bytes of a terminal. Drop the copy of the
    /// session, or clear the terminal: it starts from 0, or with the last part again.
    Restarted(Box<ErrorObject>),
    /// The last item: the server refused the watch or ended it. Do not watch again unless the person asks.
    Ended(Box<ErrorObject>),
}

/// The most bytes of pushes that wait for the app on one subscription. An app that is stopped, such as a tab in the
/// background, does not fill its memory: the client ends the subscription, and starts it again once the app has read
/// what waits.
const MOST_WAITING: usize = 8 << 20;

/// The pushes that wait for the app.
#[derive(Debug, Default)]
struct Backlog {
    bytes: usize,
    /// More than [`MOST_WAITING`] waited, and the app has not read it all yet.
    behind: bool,
}

/// The counters stay whole at every step, so a panic elsewhere while they were locked does not spoil them.
fn lock(backlog: &Mutex<Backlog>) -> MutexGuard<'_, Backlog> {
    backlog.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The client's end of a [`Watch`]. A send fails only when the app dropped its end: the `unwatch` that follows ends
/// the subscription.
#[derive(Debug)]
pub(crate) struct Items<P> {
    sender: mpsc::UnboundedSender<(usize, WatchItem<P>)>,
    backlog: Arc<Mutex<Backlog>>,
}

impl<P> Items<P> {
    pub(crate) fn send(&self, item: WatchItem<P>) {
        let _ = self.sender.unbounded_send((0, item));
    }

    /// Sends a push whose frame had `bytes`.
    pub(crate) fn push(&self, push: P, bytes: usize) {
        {
            let mut backlog = lock(&self.backlog);
            backlog.bytes += bytes;
            backlog.behind |= backlog.bytes > MOST_WAITING;
        }
        let _ = self.sender.unbounded_send((bytes, WatchItem::Push(push)));
    }

    pub(crate) fn behind(&self) -> bool {
        lock(&self.backlog).behind
    }
}

/// Both ends of a subscription.
pub(crate) fn channel<P>(key: WatchKey, commands: mpsc::UnboundedSender<Command>) -> (Items<P>, Watch<P>) {
    let (sender, items) = mpsc::unbounded();
    let backlog = Arc::<Mutex<Backlog>>::default();
    let watch = Watch {
        items,
        backlog: backlog.clone(),
        alive: Unwatch { key, commands },
    };
    (Items { sender, backlog }, watch)
}

/// A live subscription. It ends when dropped: the client tells the server.
#[derive(Debug)]
pub struct Watch<P> {
    items: mpsc::UnboundedReceiver<(usize, WatchItem<P>)>,
    backlog: Arc<Mutex<Backlog>>,
    alive: Unwatch,
}

impl<P> Stream for Watch<P> {
    type Item = WatchItem<P>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let Some((bytes, item)) = ready!(Pin::new(&mut self.items).poll_next(cx)) else {
            return Poll::Ready(None);
        };
        let caught_up = {
            let mut backlog = lock(&self.backlog);
            backlog.bytes -= bytes;
            backlog.bytes == 0 && std::mem::take(&mut backlog.behind)
        };
        if caught_up {
            self.alive.send(Command::CaughtUp);
        }
        Poll::Ready(Some(item))
    }
}

/// Ends the subscription when the app drops its [`Watch`].
#[derive(Debug)]
struct Unwatch {
    key: WatchKey,
    commands: mpsc::UnboundedSender<Command>,
}

impl Unwatch {
    /// Tells the driver about this subscription. With the driver gone, there is nothing to tell.
    fn send(&self, command: fn(WatchKey) -> Command) {
        let _ = self.commands.unbounded_send(command(self.key));
    }
}

impl Drop for Unwatch {
    fn drop(&mut self) {
        self.send(Command::Unwatch);
    }
}
