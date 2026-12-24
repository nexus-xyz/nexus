//! The text one session streams over the core protocol, held back by the person's "Show replies" choice.
//!
//! The engine sends an agent's text as it comes. The older pushes of this app's workbench are held back before they
//! are sent, so here the app does it, with the same rules ([`Reveal`]). Times are milliseconds on one clock.

use std::collections::HashSet;

use nexus_protocol::session::Delta as CoreDelta;
use nexus_session_types::reply_reveal::{ReplyStreaming, Reveal};
use nexus_workbench::draft_boundary::DraftTarget;
use nexus_workbench::event::Delta;

type Key = (String, Option<String>);

#[derive(Default)]
pub(super) struct Drafts {
    /// In the order the messages began.
    list: Vec<Draft>,
    /// Text the agent took back, which the protocol still has to say.
    taken_back: HashSet<Key>,
}

struct Draft {
    key: Key,
    reveal: Reveal,
    /// What the windows have of it.
    sent: String,
}

impl Draft {
    fn is(&self, key: &Key) -> bool {
        self.key == *key
    }

    /// What the windows miss of the text that shows at `now`.
    fn news(&mut self, thread: &str, now: u64) -> Option<Delta> {
        let shown = self.reveal.view(now).text;
        if shown == self.sent {
            return None;
        }
        let (text, offset) = match shown.strip_prefix(self.sent.as_str()) {
            Some(more) if !self.sent.is_empty() => (more.to_owned(), Some(units(&self.sent))),
            _ => (shown.to_owned(), None),
        };
        self.sent = shown.to_owned();
        Some(delta(thread, &self.key, text, offset))
    }
}

fn delta(thread: &str, (id, parent): &Key, text: String, offset: Option<u64>) -> Delta {
    Delta {
        thread_id: thread.into(),
        id: id.clone(),
        text,
        parent: parent.clone(),
        offset,
    }
}

/// The protocol counts UTF-16 units.
fn units(text: &str) -> u64 {
    text.encode_utf16().count() as u64
}

impl Drafts {
    /// All the text that streams now, on a session just watched. What came before shows at once, unless the person
    /// waits for whole replies: the older source may already show it, and text never goes back.
    pub(super) fn begin(&mut self, mode: ReplyStreaming, partials: Vec<CoreDelta>, now: u64) {
        *self = Drafts::default();
        let mode = match mode {
            ReplyStreaming::Whole => ReplyStreaming::Whole,
            ReplyStreaming::Paragraph | ReplyStreaming::Word => ReplyStreaming::Word,
        };
        for partial in partials {
            self.take(mode, partial, now);
        }
    }

    /// Takes a piece of text.
    pub(super) fn take(&mut self, mode: ReplyStreaming, piece: CoreDelta, now: u64) {
        let key = (piece.id, piece.parent);
        let at = self.list.iter().position(|draft| draft.is(&key));
        let text = match (piece.offset.map(u64::from), at) {
            (None, _) if piece.text.is_empty() => return self.ended(&key, now),
            (None, _) | (Some(0), None) => piece.text,
            (Some(offset), Some(at)) if units(self.list[at].reveal.text()) == offset => {
                self.list[at].reveal.text().to_owned() + &piece.text
            }
            // It does not follow what is held: the final event brings the text whole.
            (Some(_), _) => return,
        };
        let at = at.unwrap_or_else(|| {
            self.list.push(Draft {
                key,
                reveal: Reveal::default(),
                sent: String::new(),
            });
            self.list.len() - 1
        });
        self.list[at].reveal.push(mode, &text, now);
    }

    /// The engine has no more of this text. Text the agent took back goes. Else the turn was stopped: all of it shows
    /// until the turn's end, as in the older pushes.
    fn ended(&mut self, key: &Key, now: u64) {
        if self.taken_back.remove(key) {
            self.list.retain(|draft| !draft.is(key));
        } else if let Some(draft) = self.list.iter_mut().find(|draft| draft.is(key)) {
            draft.reveal.end(now);
        }
    }

    /// The agent took this text back.
    pub(super) fn take_back(&mut self, id: &str, parent: Option<&str>) {
        let key = (id.to_owned(), parent.map(str::to_owned));
        self.list.retain(|draft| !draft.is(&key));
        self.taken_back.insert(key);
    }

    /// An event replaced or ended these.
    pub(super) fn retire(&mut self, target: DraftTarget<'_>) {
        self.list
            .retain(|draft| !target.matches(&draft.key.0, draft.key.1.as_deref()));
        self.taken_back
            .retain(|(id, parent)| !target.matches(id, parent.as_deref()));
    }

    /// What the windows miss at `now`.
    pub(super) fn news(&mut self, thread: &str, now: u64) -> Vec<Delta> {
        self.list
            .iter_mut()
            .filter_map(|draft| draft.news(thread, now))
            .collect()
    }

    /// All the text that shows, for a window that lost its place in the text of `id`.
    pub(super) fn whole(&self, thread: &str, id: &str, parent: Option<&str>) -> Option<Delta> {
        let draft = self
            .list
            .iter()
            .find(|draft| draft.key.0 == id && draft.key.1.as_deref() == parent)?;
        Some(delta(thread, &draft.key, draft.sent.clone(), None))
    }

    /// When more shows with no new text.
    pub(super) fn wake_at(&self, now: u64) -> Option<u64> {
        self.list
            .iter()
            .filter_map(|draft| draft.reveal.view(now).wake_at)
            .min()
    }
}

#[cfg(test)]
#[path = "session_drafts_tests.rs"]
mod tests;
