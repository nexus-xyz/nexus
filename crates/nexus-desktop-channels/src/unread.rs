//! Both desktop sidebars share local read marks and mute choices. Follow the
//! workspace feed from the saved cursor across restarts. Keep message text in memory.
use super::{Channels, Context, Destination, Leave, Window, start};
use futures::StreamExt;
use gpui_kit::Task;
use nexus_board_client::{Board, Event};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, time::Duration};
use tokio::sync::mpsc::Sender;

/// A burst of messages moves the marks, and writes them, once.
const BURST: Duration = Duration::from_secs(1);
/// The wait before asking again where the Board is, after a failure.
const AGAIN: Duration = Duration::from_secs(30);

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Marks {
    /// The last event handled: the next start resumes after it.
    cursor: Option<String>,
    paths: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    muted: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    muted_threads: BTreeSet<String>,
}

/// A second window for the same account must not overwrite the first window's mute choice.
struct MutesChanged {
    scope: String,
    channels: BTreeSet<String>,
    threads: BTreeSet<String>,
}
impl gpui_kit::Global for MutesChanged {}

impl Marks {
    #[cfg(feature = "native")]
    fn allows_alert(&self, message: &super::Message) -> bool {
        !self.muted.contains(&message.channel)
            && !self.muted_threads.contains(message.re.as_ref().unwrap_or(&message.id))
    }

    /// Takes one event. True when it marked a conversation. `me` is the person's actor, and `open` the conversation on
    /// screen: neither their own message nor one they are looking at is unread.
    fn heard(&mut self, event: &Event, me: Option<&str>, open: Option<&str>) -> bool {
        self.cursor = Some(event.cursor.clone());
        let Some(message) = event.message.as_ref().filter(|_| event.kind == "message.posted") else {
            return false;
        };
        if message.deleted || Some(message.by.actor.as_str()) == me || Some(message.channel.as_str()) == open {
            return false;
        }
        self.paths.insert(message.channel.clone());
        true
    }
}

#[derive(Default)]
pub(super) struct Unread {
    pub menu: Option<super::Pane>,
    marks: Marks,
    /// The Board and person the marks belong to. None in a view with no session.
    key: Option<String>,
    feed: Option<Task<()>>,
}

impl Unread {
    pub(super) fn load(key: Option<String>) -> Self {
        let marks = key
            .as_deref()
            .and_then(crate::platform::board_unread)
            .and_then(|kept| serde_json::from_value(kept).ok())
            .unwrap_or_default();
        Self {
            menu: None,
            marks,
            key,
            feed: None,
        }
    }

    #[cfg(all(test, feature = "native"))]
    pub(super) fn following(&self) -> bool {
        self.marks.cursor.is_some()
    }

    fn save(&self) {
        if let Some(key) = self.key.as_deref()
            && let Ok(marks) = serde_json::to_value(&self.marks)
        {
            crate::platform::save_board_unread(key, marks);
        }
    }
}

enum Heard {
    /// Where the feed starts, before anything new.
    From(String),
    Event(Box<Event>),
}

/// The Board's place now, asked until it answers. None when it never will.
async fn place_now(board: &Board) -> Option<String> {
    loop {
        match board.channels(None, None).await {
            Ok(page) => return Some(page.cursor),
            Err(error) if error.is_final() => return None,
            Err(_) => nexus_board_client::sleep(AGAIN).await,
        }
    }
}

async fn follow(board: Board, mut kept: Option<String>, tx: &Sender<Heard>) {
    loop {
        let resumed = kept.is_some();
        let Some(cursor) = (match kept.take() {
            Some(cursor) => Some(cursor),
            None => place_now(&board).await,
        }) else {
            return;
        };
        if tx.send(Heard::From(cursor.clone())).await.is_err() {
            return;
        }
        let mut feed = Box::pin(board.events(None, Some(cursor)));
        while let Some(event) = feed.next().await {
            // The feed connects again by itself after any error but a final one, which ends it.
            if let Ok(event) = event
                && tx.send(Heard::Event(Box::new(event))).await.is_err()
            {
                return;
            }
        }
        // A Board can refuse a cursor it no longer keeps: start again from now, once.
        if !resumed {
            return;
        }
    }
}

impl Channels {
    /// Both desktop sidebars use the same per-account read marks.
    pub(super) fn unread(&self, path: &str) -> bool {
        cfg!(feature = "native") && self.unread.marks.paths.contains(path)
    }

    #[cfg(all(test, feature = "native"))]
    pub(super) fn mark_unread_for_test(&mut self, path: &str) {
        self.unread.marks.paths.insert(path.into());
    }

    /// Count unread conversations the current account can still access.
    pub(crate) fn unread_count(&self) -> usize {
        self.directory
            .channels
            .iter()
            .filter(|ch| self.unread(&ch.path))
            .count()
    }

    pub(crate) fn muted(&self, to: &Destination) -> bool {
        if let Some(id) = &to.root {
            self.unread.marks.muted_threads.contains(id)
        } else {
            to.path
                .as_ref()
                .is_some_and(|path| self.unread.marks.muted.contains(path))
        }
    }

    pub(crate) fn set_muted(&mut self, to: &Destination, muted: bool, cx: &mut Context<Self>) {
        let Some(path) = &to.path else { return };
        let (set, key) = match &to.root {
            Some(root) => (&mut self.unread.marks.muted_threads, root),
            None => (&mut self.unread.marks.muted, path),
        };
        if muted {
            set.insert(key.clone());
        } else {
            set.remove(key);
        }
        self.unread.save();
        if let Some(scope) = &self.unread.key {
            cx.set_global(MutesChanged {
                scope: scope.clone(),
                channels: self.unread.marks.muted.clone(),
                threads: self.unread.marks.muted_threads.clone(),
            });
        }
        cx.emit(Leave::Marks);
        cx.notify();
    }

    pub fn unread_direct(&self) -> bool {
        self.directory
            .channels
            .iter()
            .any(|ch| self.unread(&ch.path) && self.direct_attention(&ch.path))
    }

    /// Start following the Board's messages, once.
    pub(super) fn follow_unread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.unread.feed.is_some() || !cfg!(feature = "native") {
            return;
        }
        let Some(board) = self.board() else { return };
        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        let kept = self.unread.marks.cursor.clone();
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() && this.connected() && this.on_screen(cx).is_some() {
                this.mark_read(&this.destination.clone(), cx);
            }
        })
        .detach();
        cx.observe_global::<MutesChanged>(|this, cx| {
            let change = cx.global::<MutesChanged>();
            if this.unread.key.as_ref() == Some(&change.scope) {
                this.unread.marks.muted.clone_from(&change.channels);
                this.unread.marks.muted_threads.clone_from(&change.threads);
                cx.notify();
            }
        })
        .detach();
        drop(start(async move {
            tokio::select! {
                _ = tx.closed() => {},
                _ = follow(board, kept, &tx) => {},
            }
        }));
        self.unread.feed = Some(cx.spawn_in(window, async move |this, cx| {
            while let Some(first) = rx.recv().await {
                cx.background_executor().timer(BURST).await;
                let mut heard = vec![first];
                while let Ok(next) = rx.try_recv() {
                    heard.push(next);
                }
                if this
                    .update_in(cx, |this, window, cx| this.take_heard(heard, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn take_heard(&mut self, heard: Vec<Heard>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.connected() {
            return;
        }
        let open = self
            .on_screen(cx)
            .filter(|_| window.is_window_active())
            .map(str::to_owned);
        let me = self.session.as_ref().map(|session| session.actor.clone());
        let mut unknown = false;
        let mut new_thread = false;
        let mut marked = false;
        #[cfg(feature = "native")]
        let mut alert = None;
        for item in heard {
            match item {
                Heard::From(cursor) => self.unread.marks.cursor = Some(cursor),
                Heard::Event(event) => {
                    let visible = open.as_deref().filter(|_| {
                        event.message.as_ref().is_some_and(|m| {
                            if m.re.is_some() {
                                self.destination.root == m.re
                            } else {
                                self.showing_pane(super::Pane::Channel) || self.destination.root.as_ref() == Some(&m.id)
                            }
                        })
                    });
                    let incoming = self.unread.marks.heard(&event, me.as_deref(), visible);
                    if let Some(message) = event.message.as_ref() {
                        if !event.kind.starts_with("message.") {
                            continue;
                        }
                        self.refresh_hit(message);
                        new_thread |= self.conversations.mode == Some(crate::conversations::Mode::Threads)
                            && event.kind == "message.posted"
                            && message.re.as_ref().is_some_and(|root| {
                                self.activity
                                    .topics
                                    .get(&message.channel)
                                    .is_none_or(|rows| !rows.contains_key(root))
                            });
                        self.activity.note(message, me.as_deref(), incoming);
                        #[cfg(feature = "native")]
                        if incoming && let Some(at) = self.alert_for(message, chrono::Utc::now()) {
                            // One system alert per burst. All the individual conversations stay unread.
                            alert = Some(at);
                        }
                        marked = true;
                        unknown |= incoming && !self.directory.channels.iter().any(|c| c.path == message.channel);
                    }
                }
            }
        }
        self.unread.save();
        if !marked {
            return;
        }
        #[cfg(feature = "native")]
        if let Some(at) = alert
            && self
                .activity
                .attention
                .get(&at.path)
                .is_some_and(|m| m.mention && m.id == at.message)
        {
            nexus_desktop_services::notify::channel_mention(at);
        }
        self.reconcile_activity(cx);
        // New DMs and channels should appear in Unread without closing the
        // current panel, resetting a search query or interrupting a write.
        if unknown && !self.link.expanded && self.groups.editor.is_none() && self.writing.is_none() {
            self.load(crate::feed::Load::Directory(self.destination.clone()), window, cx);
        } else if new_thread {
            self.fetch_activity(true, cx);
        }
        cx.emit(Leave::Marks);
        cx.notify();
    }

    #[cfg(feature = "native")]
    fn alert_for(
        &self,
        m: &super::Message,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Option<nexus_desktop_services::notify::ChannelMention> {
        let s = self.session.as_ref()?;
        let time = chrono::DateTime::parse_from_rfc3339(&m.created_at).ok()?;
        if !s.account.current()
            || m.deleted
            || m.by.actor == s.actor
            || !self.unread.marks.allows_alert(m)
            || !(-15..=90).contains(&now.signed_duration_since(time).num_seconds())
            || !self.directory.channels.iter().any(|c| c.path == m.channel)
            || !super::mentions::addresses(&m.text, &s.actor)
        {
            return None;
        }
        Some(nexus_desktop_services::notify::ChannelMention {
            scope: s.intro_key.clone(),
            path: m.channel.clone(),
            root: m.re.clone().unwrap_or_else(|| m.id.clone()),
            message: m.id.clone(),
        })
    }

    #[cfg(feature = "native")]
    pub fn open_mention(
        &mut self,
        at: &nexus_desktop_services::notify::ChannelMention,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.writing.is_some()
            || !self
                .session
                .as_ref()
                .is_some_and(|s| s.account.current() && s.intro_key == at.scope)
            || !self.directory.channels.iter().any(|c| c.path == at.path)
        {
            return false;
        }
        self.link.expanded = false;
        self.nexus.open = false;
        self.navigate(
            Destination {
                path: Some(at.path.clone()),
                root: Some(at.root.clone()),
            },
            w,
            cx,
        );
        self.reveal_message(at.message.clone());
        true
    }

    /// The conversation the person is looking at, if one is on screen.
    fn on_screen(&self, cx: &gpui_kit::App) -> Option<&str> {
        self.destination
            .path
            .as_deref()
            .filter(|_| self.visible(cx) && self.showing_pane(self.active_pane()))
    }

    /// The person opened `at`: it is read.
    pub(super) fn mark_read(&mut self, at: &Destination, cx: &mut Context<Self>) {
        if let Some(path) = at.path.as_deref()
            && self.unread.marks.paths.remove(path)
        {
            self.activity.attention.remove(path);
            self.reconcile_activity(cx);
            self.unread.save();
            cx.emit(Leave::Marks);
            cx.notify();
        }
    }
    pub(crate) fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        for channel in &self.directory.channels {
            self.unread.marks.paths.remove(&channel.path);
            self.activity.attention.remove(&channel.path);
        }
        self.reconcile_activity(cx);
        self.unread.save();
        cx.emit(Leave::Marks);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::Marks;
    use nexus_board_client::Event;

    fn event(cursor: &str, kind: &str, channel: &str, by: &str) -> Event {
        serde_json::from_value(serde_json::json!({
            "cursor": cursor, "type": kind, "createdAt": "2026-01-01T11:00:00Z", "payload": {},
            "message": {
                "id": cursor, "channel": channel, "text": "Hello",
                "by": {"actor": by, "principal": by},
                "createdAt": "2026-01-01T11:00:00Z", "version": 1, "revision": 1
            }
        }))
        .expect("valid event")
    }

    #[cfg(feature = "native")]
    #[test]
    fn old_read_marks_load_and_thread_muting_preserves_other_unread_messages() {
        let old = serde_json::json!({"cursor":"17","paths":["design"]});
        let mut marks: Marks = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(serde_json::to_value(&marks).unwrap(), old);
        let mut reply = event("18", "message.posted", "design", "nexus:user:ada")
            .message
            .unwrap();
        reply.re = Some("3".into());
        marks.muted_threads.insert("3".into());
        assert!(!marks.allows_alert(&reply));
        reply.re = Some("5".into());
        assert!(marks.allows_alert(&reply));
        marks.muted.insert("design".into());
        assert!(!marks.allows_alert(&reply));
        assert!(marks.paths.contains("design"));
        let kept: Marks = serde_json::from_value(serde_json::to_value(&marks).unwrap()).unwrap();
        assert_eq!(kept, marks);
    }

    #[test]
    fn only_a_new_message_from_someone_else_away_from_the_screen_is_unread() {
        let mut marks = Marks::default();
        let me = Some("nexus:user:me");
        assert!(!marks.heard(&event("1", "message.posted", "help", "nexus:user:me"), me, None));
        assert!(!marks.heard(&event("2", "reaction.added", "help", "nexus:user:ada"), me, None));
        assert!(!marks.heard(
            &event("3", "message.posted", "help", "nexus:user:ada"),
            me,
            Some("help")
        ));
        assert!(marks.paths.is_empty());
        assert!(marks.heard(
            &event("4", "message.posted", "help", "nexus:user:ada"),
            me,
            Some("general")
        ));
        assert!(marks.paths.contains("help"));
        // Every event moves the place the next start resumes from, or a message already read would come back unread.
        assert!(!marks.heard(&event("5", "message.edited", "general", "nexus:user:ada"), me, None));
        assert_eq!(marks.cursor.as_deref(), Some("5"));
    }
}
