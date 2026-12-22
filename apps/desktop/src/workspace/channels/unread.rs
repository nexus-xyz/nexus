//! Which conversations hold messages the person has not seen, for the new design's Chat tab. The Board server keeps no
//! read marks, so this computer does: it follows the whole Board's live events from the last one it handled, across
//! restarts too, and marks a conversation until the person opens it. Only the new design starts the feed.
use super::{Channels, Context, Destination, Leave, Window, runtime};
use futures::StreamExt;
use gpui_kit::Task;
use nexus_board_client::{Board, Event};
use nexus_task::SpawnBoxed;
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
}

impl Marks {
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
        self.paths.insert(message.channel.clone())
    }
}

#[derive(Default)]
pub(super) struct Unread {
    marks: Marks,
    /// The Board and person the marks belong to. None in a view with no session.
    key: Option<String>,
    feed: Option<Task<()>>,
}

impl Unread {
    pub(super) fn load(key: Option<String>) -> Self {
        let marks = key
            .as_deref()
            .and_then(crate::paths::board_unread)
            .and_then(|kept| serde_json::from_value(kept).ok())
            .unwrap_or_default();
        Self { marks, key, feed: None }
    }

    fn save(&self) {
        if let Some(key) = self.key.as_deref()
            && let Ok(marks) = serde_json::to_value(&self.marks)
        {
            crate::paths::save_board_unread(key, marks);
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
            Err(_) => tokio::time::sleep(AGAIN).await,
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
    /// Whether `path` has messages the person has not seen. The classic sidebar shows no marks.
    pub(super) fn unread(&self, path: &str) -> bool {
        crate::paths::new_design() && self.unread.marks.paths.contains(path)
    }

    #[cfg(test)]
    pub(super) fn mark_unread_for_test(&mut self, path: &str) {
        self.unread.marks.paths.insert(path.into());
    }

    /// Whether a direct message waits: the one kind addressed to the person, so the only one the rail marks.
    pub(super) fn unread_direct(&self) -> bool {
        self.directory
            .rooms
            .as_ref()
            .is_some_and(|rooms| rooms.keys().any(|path| self.unread(path)))
    }

    /// Start following the Board's messages, once.
    pub(super) fn follow_unread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.unread.feed.is_some() || !crate::paths::new_design() {
            return;
        }
        let Some(board) = self.board() else { return };
        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        let kept = self.unread.marks.cursor.clone();
        runtime().spawn_boxed(async move {
            tokio::select! {
                _ = tx.closed() => {},
                _ = follow(board, kept, &tx) => {},
            }
        });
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
        let open = self.on_screen(cx).map(str::to_owned);
        let me = self.session.as_ref().map(|session| session.actor.clone());
        let mut unknown = false;
        let mut marked = false;
        for item in heard {
            match item {
                Heard::From(cursor) => self.unread.marks.cursor = Some(cursor),
                Heard::Event(event) => {
                    if self.unread.marks.heard(&event, me.as_deref(), open.as_deref()) {
                        marked = true;
                        unknown |= event
                            .message
                            .is_some_and(|message| !self.directory.channels.iter().any(|c| c.path == message.channel));
                    }
                }
            }
        }
        self.unread.save();
        if !marked {
            return;
        }
        // A conversation someone just started is not in the list yet. Never read the list under a panel being used.
        if unknown && self.conversations.mode.is_none() && !self.link.expanded && self.groups.editor.is_none() {
            self.reload_directory(window, cx);
        }
        cx.emit(Leave::Marks);
        cx.notify();
    }

    /// The conversation the person is looking at, if one is on screen.
    fn on_screen(&self, cx: &gpui_kit::App) -> Option<&str> {
        self.destination
            .path
            .as_deref()
            .filter(|_| self.visible(cx) && self.conversations.mode.is_none() && !self.link.expanded)
    }

    /// The person opened `at`: it is read.
    pub(super) fn mark_read(&mut self, at: &Destination, cx: &mut Context<Self>) {
        if let Some(path) = at.path.as_deref()
            && self.unread.marks.paths.remove(path)
        {
            self.unread.save();
            cx.emit(Leave::Marks);
            cx.notify();
        }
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
