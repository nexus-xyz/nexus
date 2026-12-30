//! What the driver tells every handle: the connection's state and the server's hello.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures::channel::mpsc;
use nexus_protocol::ServerHello;
use nexus_protocol::error::ErrorObject;

/// The connection's state.
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Connecting,
    Up,
    /// The connection dropped or did not open. The client tries again after `retry_in`.
    Waiting {
        /// The close code, when the server sent one.
        code: Option<u16>,
        /// The error that refused the hello.
        error: Option<Box<ErrorObject>>,
        retry_in: Duration,
    },
    /// The server refused the app, or closed the connection as done. Trying again unchanged will not help.
    /// [`Client::reconnect`](crate::Client::reconnect) tries once the cause is fixed.
    Stopped {
        code: Option<u16>,
        error: Option<Box<ErrorObject>>,
    },
    /// The app closed the client.
    Closed,
}

#[derive(Debug)]
struct State {
    status: Status,
    hello: Option<ServerHello>,
    listeners: Vec<mpsc::UnboundedSender<Status>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Shared(Arc<Mutex<State>>);

impl Shared {
    pub(crate) fn new() -> Self {
        Shared(Arc::new(Mutex::new(State {
            status: Status::Connecting,
            hello: None,
            listeners: Vec::new(),
        })))
    }

    /// The state stays whole at every step, so a panic elsewhere while it was locked does not spoil it.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn set(&self, status: Status) {
        let mut state = self.lock();
        if state.status == status {
            return;
        }
        state.status = status.clone();
        state
            .listeners
            .retain(|listener| listener.unbounded_send(status.clone()).is_ok());
    }

    pub(crate) fn up(&self, hello: ServerHello) {
        self.lock().hello = Some(hello);
        self.set(Status::Up);
    }

    pub(crate) fn status(&self) -> Status {
        self.lock().status.clone()
    }

    pub(crate) fn hello(&self) -> Option<ServerHello> {
        self.lock().hello.clone()
    }

    pub(crate) fn listen(&self) -> mpsc::UnboundedReceiver<Status> {
        let (sender, receiver) = mpsc::unbounded();
        let mut state = self.lock();
        // The first item is the state now, so a listener misses nothing between asking and listening.
        let _ = sender.unbounded_send(state.status.clone());
        state.listeners.push(sender);
        receiver
    }
}
