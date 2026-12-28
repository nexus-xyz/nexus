//! The list of this computer's sessions, as its engine tells it over the core protocol.
//!
//! The sidebar reads the list from the store until the engine has said all of it, and again while the engine is away.
//! An engine that is too old to send the details of a row is not asked again, so the store stays the source.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use futures::{FutureExt as _, Stream, StreamExt as _};
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::hello::Feature;
use nexus_protocol::rows::SessionRow;
use nexus_protocol::session::SessionsChanged;
use nexus_protocol_client::{Client, Status, Watch, WatchItem};
use nexus_task::SpawnBoxed as _;

use super::CodeEvent;
use super::session_logs::SessionLogs;

/// What the engine said of the list.
#[derive(Default)]
pub(super) struct SessionList(Mutex<State>);

#[derive(Default)]
struct State {
    /// Tells one watch from the next.
    watch: u64,
    task: Option<tokio::task::AbortHandle>,
    known: HashMap<String, SessionRow>,
    /// A whole list comes in pages, each with `reset`: what they say so far.
    coming: Option<HashMap<String, SessionRow>>,
    /// `known` is the list now.
    live: bool,
    /// The engine cannot tell the list, so it is not asked again until it may be another one.
    refused: bool,
}

impl State {
    /// Nothing of the list stays, and its watch ends.
    fn clear(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.known.clear();
        self.coming = None;
        self.live = false;
    }

    /// The engine says the whole list from its first page, so a list that was cut off does not go on.
    fn start(&mut self) {
        self.coming = None;
        self.live = false;
    }

    fn take(&mut self, push: SessionsChanged) {
        let rows = push.rows.into_iter().map(|row| (row.id.clone(), row));
        if push.reset && self.coming.is_none() {
            self.coming = Some(HashMap::new());
        }
        if let Some(coming) = &mut self.coming {
            coming.extend(rows);
            if !push.more {
                self.known = self.coming.take().unwrap_or_default();
                self.live = true;
            }
            return;
        }
        self.known.extend(rows);
        for id in &push.removed {
            self.known.remove(id);
        }
    }
}

impl SessionList {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Who may see the sessions changed.
    pub(super) fn leave(&self) {
        let mut state = self.state();
        state.clear();
        state.refused = false;
    }

    /// The engine may be another one, so it is asked again.
    pub(super) fn engine_ready(&self) {
        self.state().refused = false;
    }
}

impl SessionLogs {
    /// Whether the engine tells the list now, so [`CodeEvent::SessionList`] says each change of a session.
    pub fn tells_sessions(&self) -> bool {
        let state = self.list.state();
        state.live && !state.known.is_empty()
    }

    /// What `read` makes of every session of this computer, as the engine tells them now. None: it does not say, so the
    /// store has to. The first call asks the engine, and [`CodeEvent::SessionList`] says each change.
    pub(crate) fn sessions<T>(
        self: &Arc<Self>,
        read: impl FnOnce(&mut dyn Iterator<Item = &SessionRow>) -> Option<T>,
    ) -> Option<T> {
        self.watch_sessions();
        let state = self.list.state();
        // An engine with no session may not know yet who is signed in.
        if !state.live || state.known.is_empty() {
            return None;
        }
        read(&mut state.known.values())
    }

    fn watch_sessions(self: &Arc<Self>) {
        let Some((client, runtime)) = self.connection() else {
            return;
        };
        let mut state = self.list.state();
        if state.refused || state.task.is_some() {
            return;
        }
        state.watch += 1;
        let watch = client.watch_sessions(WatchSessionsArgs {
            details: true,
            ..WatchSessionsArgs::default()
        });
        let read = follow(
            Arc::downgrade(self),
            state.watch,
            client.clone(),
            watch,
            client.status_changes(),
        );
        state.task = Some(runtime.spawn_boxed(read).abort_handle());
    }

    /// Takes the next thing of watch `number`. False: it was the last one.
    fn take_list(&self, number: u64, client: &Client, next: Next) -> bool {
        let mut state = self.list.state();
        if state.watch != number || state.task.is_none() {
            return false;
        }
        let was_live = state.live;
        let mut goes_on = true;
        let mut news = false;
        match next {
            Next::Status(Status::Up | Status::Connecting) => {}
            // The engine is away. It says the whole list once it is back.
            Next::Status(_) => state.live = false,
            Next::Item(Some(WatchItem::Started { .. })) => {
                state.start();
                let tells = client
                    .hello()
                    .is_some_and(|hello| hello.features.contains(&Feature::SessionDetails));
                if !tells {
                    state.clear();
                    state.refused = true;
                    goes_on = false;
                }
            }
            Next::Item(Some(WatchItem::Push(push))) => {
                state.take(push);
                news = state.live;
            }
            Next::Item(Some(WatchItem::Ended(_))) => {
                state.clear();
                state.refused = true;
                goes_on = false;
            }
            Next::Item(None | Some(WatchItem::Restarted(_))) => {
                state.clear();
                goes_on = false;
            }
        }
        let live = state.live;
        drop(state);
        if news || live != was_live {
            self.tell(CodeEvent::SessionList);
        }
        goes_on
    }
}

enum Next {
    Item(Option<WatchItem<SessionsChanged>>),
    Status(Status),
}

/// Reads one watch until it ends. The logs do not live on for it.
async fn follow(
    logs: Weak<SessionLogs>,
    number: u64,
    client: Client,
    mut watch: Watch<SessionsChanged>,
    statuses: impl Stream<Item = Status> + Send + 'static,
) {
    let mut statuses = statuses.boxed().fuse();
    loop {
        let next = futures::select_biased! {
            // A drop is heard before what the next connection says.
            status = statuses.next() => status.map_or(Next::Item(None), Next::Status),
            item = watch.next().fuse() => Next::Item(item),
        };
        if !logs.upgrade().is_some_and(|logs| logs.take_list(number, &client, next)) {
            return;
        }
    }
}

#[cfg(test)]
#[path = "session_list_tests.rs"]
mod tests;
