//! The session rows' subscription, as an entity.

use futures::StreamExt as _;
use gpui_kit::{Context, Task};
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::session::SessionsChanged;
use nexus_protocol_client::{Client, WatchItem};
use nexus_session_store::SessionList;

/// The session rows, live. A sidebar observes it and reads [`list`](Self::list). The subscription ends with the entity.
pub struct SessionsFeed {
    list: SessionList,
    ended: Option<Box<ErrorObject>>,
    _watching: Task<()>,
}

impl SessionsFeed {
    pub fn new(client: &Client, filter: WatchSessionsArgs, cx: &mut Context<Self>) -> Self {
        let mut items = client.watch_sessions(filter).ready_chunks(64);
        SessionsFeed {
            list: SessionList::default(),
            ended: None,
            _watching: cx.spawn(async move |feed, cx| {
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
            }),
        }
    }

    pub fn list(&self) -> &SessionList {
        &self.list
    }

    /// Why the server refused or ended the list. The rows shown then are the last ones it told.
    pub fn ended(&self) -> Option<&ErrorObject> {
        self.ended.as_deref()
    }

    /// Returns whether what a view shows changed.
    fn take(&mut self, item: WatchItem<SessionsChanged>) -> bool {
        match item {
            WatchItem::Push(push) => self.list.apply(push),
            // The old rows stay until the whole new list is here.
            WatchItem::Started { .. } | WatchItem::Restarted(_) => {
                self.list.watch_again();
                false
            }
            WatchItem::Ended(error) => {
                self.ended = Some(error);
                true
            }
        }
    }
}
