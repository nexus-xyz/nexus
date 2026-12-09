//! The open chat, in two parts.
//!
//! - Its head, [`ChatHead`], says which chat is open: its id, the title over the main area, and whether it is
//!   archived. It is its own entity behind [`OpenChatHead`]: a change through `edit_head` sends
//!   [`ChatHeadEvent::Changed`], so a view can follow the open chat without the whole window drawing again.
//! - [`OpenChat`] also holds its transcript's entries and the id the next entry takes. An entry can change in place
//!   (`entries_mut`), but entries come and go only through the methods here, and each new one takes its id from
//!   [`OpenChat::next_id`], so an entry keeps its animation and hover group when others come and go.

use gpui_kit::{App, AppContext, Context, Entity, EventEmitter, SharedString, Subscription};

use super::transcript::Entry;

/// Which chat is open: its id, the title over the main area, and whether it is archived.
#[derive(Default, Clone, PartialEq)]
pub(super) struct ChatHead {
    /// The open chat's id; `None` is a new chat, made on its first message. Shared, so `edit`'s before/after
    /// compare costs no allocation.
    id: Option<SharedString>,
    /// The title over the main area: the open chat's, or the name of the session or page shown in its place.
    title: SharedString,
    archived: bool,
}

impl ChatHead {
    /// No chat open yet, under this title.
    pub(super) fn new(title: SharedString) -> Self {
        Self {
            title,
            ..Self::default()
        }
    }

    /// The open chat's id; `None` is a new chat (or no chat is shown).
    pub(super) fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// Whether `id` is the open chat.
    pub(super) fn is(&self, id: &str) -> bool {
        self.id.as_deref() == Some(id)
    }

    /// The title over the main area.
    pub(super) fn title(&self) -> &SharedString {
        &self.title
    }

    /// Show this chat (`None`: a new one) under this title.
    pub(super) fn show(&mut self, id: Option<String>, title: SharedString) {
        self.id = id.map(SharedString::from);
        self.title = title;
    }

    /// The new chat was made: it has this id now.
    pub(super) fn made(&mut self, id: String) {
        self.id = Some(id.into());
    }

    /// No chat is open: no id and no title.
    pub(super) fn leave(&mut self) {
        self.id = None;
        self.title = SharedString::default();
    }

    /// Put this title over the main area (a rename, or a session or page shown in the chat's place). Gives back
    /// the title it replaces.
    pub(super) fn set_title(&mut self, title: SharedString) -> SharedString {
        std::mem::replace(&mut self.title, title)
    }

    pub(super) fn archived(&self) -> bool {
        self.archived
    }

    pub(super) fn set_archived(&mut self, archived: bool) {
        self.archived = archived;
    }
}

/// What the open chat's head says when it changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChatHeadEvent {
    /// The open chat, its title or its archived state changed.
    Changed,
}

impl EventEmitter<ChatHeadEvent> for ChatHead {}

/// The window's handle on the open chat's head: the entity and the window's subscription to its changes.
pub(super) struct OpenChatHead {
    entity: Entity<ChatHead>,
    _changed: Subscription,
}

impl OpenChatHead {
    /// No chat open yet, under this title. `on_change` runs in the window after each change.
    pub(super) fn new<V: 'static>(
        title: SharedString,
        cx: &mut Context<V>,
        on_change: impl Fn(&mut V, &mut Context<V>) + 'static,
    ) -> Self {
        let entity = cx.new(|_| ChatHead::new(title));
        let changed = cx.subscribe(&entity, move |this, _, _: &ChatHeadEvent, cx| on_change(this, cx));
        Self {
            entity,
            _changed: changed,
        }
    }

    /// The head as it is now.
    pub(super) fn state<'a>(&self, cx: &'a App) -> &'a ChatHead {
        self.entity.read(cx)
    }

    /// Change the head. When it ends up different, it sends `ChatHeadEvent::Changed` and draws its observers
    /// again; an edit that leaves it as it was (a stream showing the same chat again) sends nothing.
    pub(super) fn edit<R>(&self, cx: &mut App, change: impl FnOnce(&mut ChatHead) -> R) -> R {
        self.entity.update(cx, |head, cx| {
            let before = head.clone();
            let result = change(head);
            if *head != before {
                cx.emit(ChatHeadEvent::Changed);
                cx.notify();
            }
            result
        })
    }
}

/// The open chat: its head (an entity) and its transcript's entries with the id the next entry takes.
pub(super) struct OpenChat {
    head: OpenChatHead,
    entries: Vec<Entry>,
    /// The last id given to an entry. Background chats take theirs from here too, so ids never repeat in a window.
    next_entry: usize,
}

impl OpenChat {
    /// No chat open yet, under this title. `on_change` runs in the window after each change of the head.
    pub(super) fn new<V: 'static>(
        title: SharedString,
        cx: &mut Context<V>,
        on_change: impl Fn(&mut V, &mut Context<V>) + 'static,
    ) -> Self {
        Self {
            head: OpenChatHead::new(title, cx, on_change),
            entries: Vec::new(),
            next_entry: 0,
        }
    }

    /// Which chat is open, its title and whether it is archived.
    pub(super) fn head<'a>(&self, cx: &'a App) -> &'a ChatHead {
        self.head.state(cx)
    }

    /// Change the head (see [`OpenChatHead::edit`]).
    pub(super) fn edit_head<R>(&self, cx: &mut App, change: impl FnOnce(&mut ChatHead) -> R) -> R {
        self.head.edit(cx, change)
    }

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

    /// Tests: give the next entries ids after `last`, as if `last` entries were made before.
    #[cfg(test)]
    pub(super) fn set_next_id(&mut self, last: usize) {
        self.next_entry = last;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Chat(OpenChat);

    #[gpui_kit::test]
    fn entry_ids_never_repeat(cx: &mut gpui_kit::TestAppContext) {
        let host = cx.new(|cx| Chat(OpenChat::new("New chat".into(), cx, |_: &mut Chat, _| {})));
        host.update(cx, |Chat(chat), _| entry_ids_never_repeat_in(chat));
    }

    fn entry_ids_never_repeat_in(chat: &mut OpenChat) {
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

    #[test]
    fn the_open_chat_owns_its_id_and_title() {
        let mut chat = ChatHead::new("New chat".into());
        assert_eq!((chat.id(), chat.title().as_ref()), (None, "New chat"));
        chat.show(Some("a".into()), "Plans".into());
        assert!(chat.is("a") && !chat.is("b"));
        // A rename that fails puts the old title back.
        let before = chat.set_title("Trip".into());
        chat.set_title(before);
        assert_eq!(chat.title().as_ref(), "Plans");
        chat.leave();
        assert_eq!((chat.id(), chat.title().as_ref()), (None, ""));
        chat.made("c".into());
        assert_eq!(chat.id(), Some("c"));
    }

    struct Host {
        head: OpenChatHead,
        changes: usize,
    }

    #[gpui_kit::test]
    fn an_edit_of_the_head_tells_the_window_only_when_it_changes(cx: &mut gpui_kit::TestAppContext) {
        let host = cx.new(|cx| Host {
            head: OpenChatHead::new("New chat".into(), cx, |host: &mut Host, _| host.changes += 1),
            changes: 0,
        });
        host.update(cx, |host, cx| {
            host.head.edit(cx, |head| head.show(Some("a".into()), "Plans".into()));
            assert!(host.head.state(cx).is("a"));
        });
        cx.run_until_parked();
        host.update(cx, |host, cx| {
            assert_eq!(host.changes, 1, "one edit, one change");
            host.head.edit(cx, |head| head.set_title("Trip".into()));
            host.head.edit(cx, |head| head.set_archived(true));
            // Showing the same chat again changes nothing, so it sends nothing.
            host.head.edit(cx, |head| head.set_archived(true));
        });
        cx.run_until_parked();
        host.read_with(cx, |host, cx| {
            assert_eq!(host.changes, 3, "the edit that changed nothing sent nothing");
            let head = host.head.state(cx);
            assert_eq!((head.title().as_ref(), head.archived()), ("Trip", true));
        });
    }
}
