//! The person's organizations and projects, as an entity.

use futures::StreamExt as _;
use gpui_kit::{Context, Task};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::session::AccountChanged;
use nexus_protocol_client::{Client, WatchItem};
use nexus_session_store::AccountList;

/// The person's organizations and projects, live. The subscription ends with the entity.
pub struct AccountFeed {
    list: AccountList,
    ended: Option<Box<ErrorObject>>,
    _watching: Task<()>,
}

impl AccountFeed {
    pub fn new(client: &Client, cx: &mut Context<Self>) -> Self {
        let mut items = client.watch_account();
        AccountFeed {
            list: AccountList::default(),
            ended: None,
            _watching: cx.spawn(async move |feed, cx| {
                while let Some(item) = items.next().await {
                    let taken = feed.update(cx, |feed, cx| {
                        if feed.take(item) {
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

    pub fn list(&self) -> &AccountList {
        &self.list
    }

    /// Why the server refused or ended the list. An app's own engine has no account, and refuses it.
    pub fn ended(&self) -> Option<&ErrorObject> {
        self.ended.as_deref()
    }

    /// Returns whether what a view shows changed.
    fn take(&mut self, item: WatchItem<AccountChanged>) -> bool {
        match item {
            WatchItem::Push(push) => self.list.apply(push),
            // The old names stay until the whole new list is here.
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
