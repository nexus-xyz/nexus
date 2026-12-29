//! ⌘Z on a PDF's notes: one history for the open PDF, most recent change first. A stroke drawn, strokes rubbed out and a
//! note deleted (⌫ on a card, a passage or a desk note, "Delete note" in a menu, Delete in a passage's popover) are each
//! one entry; ⌘Z takes back the last, and the notes are saved as for any change (`notes_changed`). The ink pushes its
//! entries here (`pdf_ink.rs`), and deleting a note does too (`pdf_cards.rs`). The key is the page's own, bound in
//! `NOTE_KEYS_CONTEXT`: a card being typed in keeps ⌘Z for its words. With nothing to take back it goes on.

use super::super::pdf_notes::{Note, NoteId};
use super::pdf_ink::{Target, put_back, take_off};
use super::*;

/// How many changes ⌘Z can take back.
const MOST_UNDO: usize = 200;

/// A change ⌘Z takes back.
pub(super) enum Change {
    /// A stroke drawn on a page or a card.
    Drew(Target, Vec<[f32; 2]>),
    /// Strokes rubbed out, each with its note.
    Erased(Target, Vec<(NoteId, Vec<[f32; 2]>)>),
    /// A note deleted, exactly as it was: its id, kind, anchor, card, ink, colour and lifted place.
    Deleted(Box<Note>),
    /// Notes brought in from other apps' marks, all at once (`pdf_bring_in.rs`).
    Imported(Vec<NoteId>),
}

/// What ⌘Z takes back, the last change at the end; the oldest go past `MOST_UNDO`.
#[derive(Default)]
pub(super) struct History {
    changes: Vec<Change>,
}

impl History {
    pub(super) fn push(&mut self, change: Change) {
        if self.changes.len() >= MOST_UNDO {
            self.changes.remove(0);
        }
        self.changes.push(change);
    }

    fn pop(&mut self) -> Option<Change> {
        self.changes.pop()
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.changes.len()
    }
}

impl FileView {
    /// ⌘Z: take back the last change to the notes: a stroke drawn, strokes rubbed out, or a note deleted. Answers whether
    /// there was one (if not, the key goes on).
    pub(super) fn undo_notes(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        if pdf.notes.ink.takes_escape() {
            return false;
        }
        let Some(change) = pdf.notes.undo.pop() else {
            return false;
        };
        // An import comes back whole, and its marks are offered again (`pdf_bring_in.rs`).
        if let Change::Imported(ids) = change {
            let kept = pdf.notes.take_back_import(&ids);
            self.kept_after_undo(kept, cx);
            self.notes_changed(cx);
            return true;
        }
        let Some(notes) = pdf.notes.notes.as_mut() else {
            return false;
        };
        match change {
            Change::Drew(target, stroke) => take_off(notes, &target, &stroke),
            Change::Erased(target, removed) => put_back(notes, &target, removed),
            Change::Deleted(note) => {
                let id = note.id.clone();
                if notes.add(*note).is_err() {
                    log::warn!("the PDF's notes are full: a deleted note was not brought back");
                    return true;
                }
                pdf.notes.selected = Some(id);
            }
            Change::Imported(_) => {}
        }
        self.notes_changed(cx);
        true
    }
}

#[cfg(test)]
#[path = "pdf_undo_tests.rs"]
mod tests;
