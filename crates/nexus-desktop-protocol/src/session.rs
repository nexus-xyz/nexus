//! One session's subscription, as an entity.

use futures::StreamExt as _;
use gpui_kit::{Context, Task};
use nexus_protocol::session::{SessionPush, SubscriptionEnded};
use nexus_protocol_client::{Client, WatchItem};
use nexus_session_store::{Applied, SessionStore};

/// The most pushes one update takes. A long catch-up draws a few times, not once for each page.
const AT_ONCE: usize = 256;

/// One session, live. A view observes it and reads [`store`](Self::store). The subscription ends with the entity.
pub struct SessionFeed {
    client: Client,
    store: SessionStore,
    _watching: Task<()>,
}

impl SessionFeed {
    pub fn new(client: Client, session: impl Into<String>, cx: &mut Context<Self>) -> Self {
        let store = SessionStore::new(session);
        SessionFeed {
            _watching: watch(&client, &store, cx),
            client,
            store,
        }
    }

    pub fn store(&self) -> &SessionStore {
        &self.store
    }

    /// Opens the session again after the server ended its subscription (`Phase::Ended`), when the person asks.
    pub fn open_again(&mut self, cx: &mut Context<Self>) {
        self.store.reset();
        self._watching = watch(&self.client, &self.store, cx);
        cx.notify();
    }

    /// Returns whether what a view shows changed.
    fn take(&mut self, item: WatchItem<SessionPush>) -> bool {
        match item {
            // The client watches again by itself, so `WatchAgain` only changes the phase.
            WatchItem::Push(push) => return self.store.apply(push) != Applied::Unchanged,
            WatchItem::Started { after, .. } => self.store.started(after),
            WatchItem::Restarted(_) => self.store.reset(),
            WatchItem::Ended(error) => {
                self.store
                    .apply(SessionPush::Ended(SubscriptionEnded { error: *error }));
            }
        }
        true
    }
}

fn watch(client: &Client, store: &SessionStore, cx: &mut Context<SessionFeed>) -> Task<()> {
    let mut items = client
        .watch_session(store.session(), store.after())
        .ready_chunks(AT_ONCE);
    cx.spawn(async move |feed, cx| {
        while let Some(items) = items.next().await {
            let taken = feed.update(cx, |feed, cx| {
                let mut changed = false;
                for item in items {
                    changed |= feed.take(item);
                }
                if changed {
                    cx.notify();
                }
            });
            if taken.is_err() {
                return;
            }
        }
    })
}
