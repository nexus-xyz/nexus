//! Streamed text: what each delta does to its item, before the item's final event replaces it.

use std::collections::HashSet;

use nexus_protocol::facts::TextKind;
use nexus_protocol::session::Delta;

/// One item's text so far: an answer or a thinking block that still streams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partial {
    /// The id its final event will carry.
    pub id: String,
    pub text: String,
    /// The sub-agent's tool call the text belongs to. `None`: the main answer.
    pub parent: Option<String>,
    /// Whether it is an answer or the agent's thinking. `None`: the server does not say.
    pub kind: Option<TextKind>,
    /// `text`'s length in UTF-16 units, so an append does not count the text again.
    units: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Partials {
    items: Vec<Partial>,
    /// Items whose final event is stored. Later deltas for them are old.
    finished: HashSet<String>,
    /// Items a bad `offset` broke. They show nothing until their next whole text.
    broken: HashSet<String>,
}

impl Partials {
    pub(crate) fn items(&self) -> &[Partial] {
        &self.items
    }

    /// The item's final event arrived.
    pub(crate) fn finish(&mut self, id: &str) {
        self.remove(id);
        self.broken.remove(id);
        self.finished.insert(id.to_owned());
    }

    /// The main agent's turn ended, so none of its text streams on. This drops a partial whose final event came as
    /// `omitted`, which names no item. A sub-agent can work on after the turn.
    pub(crate) fn end_turn(&mut self) {
        self.items.retain(|item| item.parent.is_some());
    }

    /// `sessionLive`: these texts stream now, and no others.
    pub(crate) fn replace(&mut self, partials: Vec<Delta>) {
        self.items.clear();
        self.broken.clear();
        for partial in partials {
            self.apply(Delta {
                offset: None,
                ..partial
            });
        }
    }

    /// Applies one delta. Returns whether the shown text changed.
    pub(crate) fn apply(&mut self, delta: Delta) -> bool {
        if self.finished.contains(&delta.id) {
            return false;
        }
        match delta.offset {
            None => {
                self.broken.remove(&delta.id);
                if delta.text.is_empty() {
                    self.remove(&delta.id)
                } else {
                    self.set(delta)
                }
            }
            Some(offset) => self.follow(delta, offset as usize),
        }
    }

    /// The whole text so far.
    fn set(&mut self, delta: Delta) -> bool {
        let partial = Partial {
            units: units(&delta.text),
            id: delta.id,
            text: delta.text,
            parent: delta.parent,
            kind: delta.kind,
        };
        match self.items.iter_mut().find(|item| item.id == partial.id) {
            Some(item) if *item == partial => return false,
            Some(item) => *item = partial,
            None => self.items.push(partial),
        }
        true
    }

    /// New text after the first `offset` units of the text so far.
    fn follow(&mut self, delta: Delta, offset: usize) -> bool {
        if self.broken.contains(&delta.id) {
            return false;
        }
        let Some(item) = self.items.iter_mut().find(|item| item.id == delta.id) else {
            // Nothing to follow. From 0, the text is whole all the same.
            if offset > 0 {
                self.broken.insert(delta.id);
                return false;
            }
            return !delta.text.is_empty() && self.set(delta);
        };
        let Some(keep) = byte_at(item, offset) else {
            self.remove(&delta.id);
            self.broken.insert(delta.id);
            return true;
        };
        if delta.text.is_empty() || item.text[keep..] == delta.text {
            return false;
        }
        item.text.truncate(keep);
        item.text.push_str(&delta.text);
        item.units = offset + units(&delta.text);
        true
    }

    fn remove(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        self.items.len() != before
    }
}

/// The byte where UTF-16 unit `offset` of the item's text starts. `None`: past the text, or inside a surrogate pair.
fn byte_at(item: &Partial, offset: usize) -> Option<usize> {
    if offset == item.units {
        return Some(item.text.len());
    }
    let mut at = 0;
    for (byte, char) in item.text.char_indices() {
        if at >= offset {
            return (at == offset).then_some(byte);
        }
        at += char.len_utf16();
    }
    None
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}
