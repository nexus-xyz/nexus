//! Read a bounded batch when someone asks to catch up. Never start a
//! subscription per channel or prefetch the entire workspace at sign-in.
use super::*;
use crate::{Channels, Context, Pane, conversations::Mode, start};
const PAGE: u32 = 80;

impl crate::position::Row for Destination {
    // A list contains either thread roots or conversation paths, never a mix.
    fn key(&self) -> &str {
        self.root.as_deref().or(self.path.as_deref()).unwrap_or_default()
    }
}

impl Channels {
    pub(crate) fn draft_at(&self, at: &Destination, cx: &gpui_kit::App) -> bool {
        let pane = if at.root.is_some() { Pane::Thread } else { Pane::Channel };
        self.drafts.contains_key(at)
            || (self.target(pane) == *at && self.pane(pane).editor.edit.is_none() && self.pane(pane).has_draft(cx))
    }

    pub(crate) fn reconcile_activity(&mut self, cx: &mut Context<Self>) {
        let Some(mode @ (Mode::Threads | Mode::Unread)) = self.conversations.mode else {
            return;
        };
        self.activity.active_draft =
            mode == Mode::Threads && self.destination.root.is_some() && self.draft_at(&self.destination, cx);
        let mut order = Vec::new();
        for channel in &self.directory.channels {
            let path = &channel.path;
            if mode == Mode::Unread {
                if self.unread(path) {
                    order.push(Destination {
                        path: Some(path.clone()),
                        root: None,
                    });
                }
                continue;
            }
            for t in self
                .activity
                .topics
                .get(path)
                .into_iter()
                .flat_map(|rows| rows.values())
            {
                if t.replies > 0 {
                    order.push(Destination {
                        path: Some(path.clone()),
                        root: Some(t.first.id.clone()),
                    });
                }
            }
        }
        if mode == Mode::Threads {
            // A reply draft may precede the first reply, or belong to a thread
            // outside the latest page. Both still need a path back.
            for draft in self.drafts.keys().chain(std::iter::once(&self.destination)) {
                if draft.root.is_some()
                    && self.draft_at(draft, cx)
                    && !order.contains(draft)
                    && self
                        .directory
                        .channels
                        .iter()
                        .any(|ch| draft.path.as_ref() == Some(&ch.path))
                {
                    order.push(draft.clone());
                }
            }
            if self.activity.drafts_only {
                order.retain(|to| self.draft_at(to, cx));
            }
        }
        order.sort_by_cached_key(|to| {
            let time = if mode == Mode::Unread {
                to.path.as_deref().and_then(|path| self.activity.unread_preview(path))
            } else {
                self.activity.topic(to).map(Topic::latest)
            };
            let priority = if mode == Mode::Unread {
                to.path.as_deref().is_some_and(|path| self.direct_attention(path))
            } else {
                self.draft_at(to, cx)
            };
            std::cmp::Reverse((priority, time.map(|m| m.time.clone()), to.path.clone(), to.root.clone()))
        });
        if self.activity.order != order || self.activity.list.is_none() {
            if let Some(list) = &self.activity.list {
                crate::position::reconcile(list, &self.activity.order, &order, None);
            } else {
                self.activity.list = Some(gpui_kit::ListState::new(
                    order.len(),
                    gpui_kit::ListAlignment::Top,
                    gpui_kit::px(320.),
                ));
            }
            self.activity.order = order;
        }
    }

    pub(crate) fn direct_attention(&self, path: &str) -> bool {
        self.directory.room(path).is_some() || self.activity.unread_preview(path).is_some_and(|m| m.mention)
    }

    pub(crate) fn prepare_activity(&mut self, cx: &mut Context<Self>) {
        // Drop previews when a private room or channel disappears.
        let paths = self
            .directory
            .channels
            .iter()
            .map(|c| c.path.as_str())
            .collect::<std::collections::HashSet<_>>();
        self.activity.topics.retain(|k, _| paths.contains(k.as_str()));
        self.activity.latest.retain(|k, _| paths.contains(k.as_str()));
        self.activity.attention.retain(|k, _| paths.contains(k.as_str()));
        self.activity.loading = None;
        self.activity.refresh_pending = false;
        self.activity.older = None;
        self.activity.failed = false;
        self.reconcile_activity(cx);
        if matches!(self.conversations.mode, Some(Mode::Unread | Mode::Threads))
            || (cfg!(feature = "native") && self.directory.rooms.as_ref().is_some_and(|rooms| !rooms.is_empty()))
        {
            self.load_activity(cx);
        }
    }

    pub(crate) fn load_activity(&mut self, cx: &mut Context<Self>) {
        self.fetch_activity(false, cx);
    }

    // One read per burst when the first reply arrives on a thread we haven't
    // loaded yet. Keep the pagination cursor when refreshing the newest page.
    pub(crate) fn fetch_activity(&mut self, newest: bool, cx: &mut Context<Self>) {
        if self.activity.loading.is_some() {
            self.activity.refresh_pending |= newest;
            return;
        }
        let Some(board) = self.board() else { return };
        let before = if newest { None } else { self.activity.older.clone() };
        let overview = matches!(self.conversations.mode, Some(Mode::Unread | Mode::Threads));
        let job = start(async move {
            if overview {
                board.recent_threads(before.as_deref(), PAGE).await
            } else {
                board.threads("dm/", None, Some(PAGE)).await
            }
        });
        self.activity.failed = false;
        self.activity.loading = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            if this
                .update(cx, |this, cx| {
                    this.activity.loading = None;
                    if this.board().is_none() {
                        return;
                    }
                    match result {
                        Ok(Ok(mut page)) => {
                            // A removed DM must never show up under a public channel name.
                            let visible = this
                                .directory
                                .channels
                                .iter()
                                .map(|c| &c.path)
                                .collect::<std::collections::HashSet<_>>();
                            page.threads.retain(|row| {
                                visible.contains(&row.message.channel)
                                    && (!row.message.channel.starts_with("dm/")
                                        || this.directory.room(&row.message.channel).is_some())
                            });
                            this.activity
                                .snapshot(&page.threads, this.session.as_ref().map(|s| s.actor.as_str()));
                            if overview && !newest {
                                this.activity.older = page.older;
                            }
                        }
                        _ => this.activity.failed = overview,
                    }
                    this.reconcile_activity(cx);
                    if std::mem::take(&mut this.activity.refresh_pending)
                        && this.conversations.mode == Some(Mode::Threads)
                    {
                        this.fetch_activity(true, cx);
                    }
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Channels closed during activity read");
            }
        }));
        cx.notify();
    }
}

impl Activity {
    pub(crate) fn unread_preview(&self, path: &str) -> Option<&Preview> {
        self.attention.get(path).or_else(|| self.latest.get(path))
    }
}
