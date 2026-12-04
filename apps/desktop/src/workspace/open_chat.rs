//! The open chat's transcript: its entries, the id the next entry takes, and whether the chat is archived. An entry
//! can change in place (`entries_mut`), but entries come and go only through the methods here, and each new one takes
//! its id from [`OpenChat::next_id`], so an entry keeps its animation and hover group when others come and go.

use super::transcript::Entry;

#[derive(Default)]
pub(super) struct OpenChat {
    entries: Vec<Entry>,
    /// The last id given to an entry. Background chats take theirs from here too, so ids never repeat in a window.
    next_entry: usize,
    archived: bool,
}

impl OpenChat {
    pub(super) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entries, to change one in place. Adding or removing one goes through the other methods.
    pub(super) fn entries_mut(&mut self) -> &mut [Entry] {
        &mut self.entries
    }

    /// A new entry id, never given before in this window.
    pub(super) fn next_id(&mut self) -> usize {
        self.next_entry += 1;
        self.next_entry
    }

    /// Ids up to `last` are taken elsewhere (a chat run kept off screen): the next one comes after them.
    pub(super) fn taken_up_to(&mut self, last: usize) {
        self.next_entry = self.next_entry.max(last);
    }

    /// Add an entry with a new id at the end.
    pub(super) fn push_new(&mut self, make: impl FnOnce(usize) -> Entry) {
        let id = self.next_id();
        self.entries.push(make(id));
    }

    /// Add entries built elsewhere (with ids from `next_id`) at the end.
    pub(super) fn extend(&mut self, entries: impl IntoIterator<Item = Entry>) {
        self.entries.extend(entries);
    }

    /// Show these entries in place of the ones shown.
    pub(super) fn set_entries(&mut self, entries: Vec<Entry>) {
        self.entries = entries;
    }

    /// Take the entries out, for a chat that leaves the screen still running or kept built.
    pub(super) fn take_entries(&mut self) -> Vec<Entry> {
        std::mem::take(&mut self.entries)
    }

    /// Drop the entries from `len` on.
    pub(super) fn truncate(&mut self, len: usize) {
        self.entries.truncate(len);
    }

    pub(super) fn clear_entries(&mut self) {
        self.entries.clear();
    }

    pub(super) fn archived(&self) -> bool {
        self.archived
    }

    pub(super) fn set_archived(&mut self, archived: bool) {
        self.archived = archived;
    }

    /// Tests: give the next entries ids after `last`, as if `last` entries were made before.
    #[cfg(test)]
    pub(super) fn set_next_id(&mut self, last: usize) {
        self.next_entry = last;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_ids_never_repeat() {
        let mut chat = OpenChat::default();
        chat.push_new(|id| Entry::user(id, "one".into()));
        chat.push_new(|id| Entry::user(id, "two".into()));
        assert_eq!(chat.entries().iter().map(|entry| entry.id).collect::<Vec<_>>(), [1, 2]);
        // A run off screen made ids up to 7: the next one here is 8.
        chat.taken_up_to(7);
        chat.taken_up_to(3);
        assert_eq!(chat.next_id(), 8);
        chat.truncate(1);
        chat.push_new(|id| Entry::user(id, "three".into()));
        assert_eq!(chat.entries().iter().map(|entry| entry.id).collect::<Vec<_>>(), [1, 9]);
        let taken = chat.take_entries();
        assert_eq!(taken.len(), 2);
        assert!(chat.entries().is_empty());
        chat.push_new(|id| Entry::user(id, "four".into()));
        assert_eq!(chat.entries()[0].id, 10);
    }
}
