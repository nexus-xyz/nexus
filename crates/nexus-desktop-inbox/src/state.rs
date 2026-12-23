//! What an Inbox holds while it is open: the pages read so far, the filter, and which answers still count.

use gpui_kit::*;

use crate::rules::{Filter, Item, Page, PageRequest};

/// What the Inbox shows.
pub struct InboxState {
    /// The host's own name for this state, for what it keeps beside it. The browser has none.
    pub scope: String,
    /// Unread notifications, for the Inbox row and the title bar's Inbox button.
    pub unread: usize,
    pub filter: Filter,
    /// Gateway's notifications, as read so far.
    pub items: Vec<Item>,
    pub next_cursor: Option<String>,
    /// How many pages are read; a refresh only replaces the list while it is one page.
    pub pages: usize,
    next_request: u64,
    reads: std::collections::HashMap<Option<String>, u64>,
    counted_pages: std::collections::HashSet<Option<String>>,
    /// Only the furthest requested page may advance pagination or finish Load more.
    frontier: Option<u64>,
    pub loaded: bool,
    pub loading_more: bool,
    /// This Gateway has no inbox for the person (404 or 403).
    pub unavailable: bool,
    /// Why the first read failed.
    pub error: Option<SharedString>,
    /// Why the last action did not work.
    pub note: Option<SharedString>,
    pub scroll: ScrollHandle,
    /// Groups the person opened: an account day's key, or the first item's id for other same-kind activity.
    pub expanded: std::collections::HashSet<String>,
    /// The row under the pointer, by its entry's id: its actions open left of its time.
    pub hovered: Option<String>,
}

impl InboxState {
    pub fn new(scope: String) -> InboxState {
        InboxState {
            scope,
            unread: 0,
            filter: Filter::All,
            items: Vec::new(),
            next_cursor: None,
            pages: 0,
            next_request: 0,
            reads: Default::default(),
            counted_pages: Default::default(),
            frontier: None,
            loaded: false,
            loading_more: false,
            unavailable: false,
            error: None,
            note: None,
            scroll: ScrollHandle::new(),
            expanded: Default::default(),
            hovered: None,
        }
    }
    pub fn begin(&mut self, cursor: Option<String>) -> PageRequest {
        self.next_request += 1;
        let request = PageRequest {
            id: self.next_request,
            cursor,
            unread: self.filter == Filter::Unread,
        };
        self.reads.insert(request.cursor.clone(), request.id);
        if request.cursor.is_some() || (self.pages <= 1 && !self.loading_more) {
            self.frontier = Some(request.id);
        }
        if request.cursor.is_some() {
            self.loading_more = true;
        }
        request
    }

    pub fn select_filter(&mut self, filter: Filter) {
        self.filter = filter;
        self.items.clear();
        self.next_cursor = None;
        self.pages = 0;
        self.reads.clear();
        self.counted_pages.clear();
        self.frontier = None;
        self.loaded = false;
        self.loading_more = false;
        self.error = None;
        self.note = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    /// Read all, on screen at once: every loaded notification turns read. The ids that were unread.
    pub fn read_all(&mut self) -> Vec<String> {
        self.note = None;
        self.items
            .iter_mut()
            .filter(|item| !item.read)
            .map(|item| {
                item.read = true;
                item.id.clone()
            })
            .collect()
    }

    pub fn received(&mut self, request: &PageRequest, page: Result<Option<Page>, String>) {
        if request.unread != (self.filter == Filter::Unread) || self.reads.get(&request.cursor) != Some(&request.id) {
            return;
        }
        let append = request.cursor.is_some();
        let frontier = self.frontier == Some(request.id);
        if frontier {
            self.loading_more = false;
        }
        match page {
            Ok(None) if request.id == self.next_request => {
                self.unavailable = true;
                self.loaded = true;
                self.items.clear();
                self.next_cursor = None;
                self.pages = 0;
                self.reads.clear();
                self.counted_pages.clear();
                self.frontier = None;
                self.loading_more = false;
            }
            Ok(None) => {}
            Ok(Some(page)) => {
                self.unavailable = false;
                self.error = None;
                self.loaded = true;
                if append {
                    for item in page.items {
                        if let Some(held) = self.items.iter_mut().find(|held| held.id == item.id) {
                            *held = item;
                        } else {
                            self.items.push(item);
                        }
                    }
                } else if self.pages <= 1 {
                    self.items = page.items;
                } else {
                    let mut items = page.items;
                    for item in self.items.drain(..) {
                        if !items.iter().any(|fresh| fresh.id == item.id) {
                            items.push(item);
                        }
                    }
                    self.items = items;
                }
                self.counted_pages.insert(request.cursor.clone());
                self.pages = self.counted_pages.len();
                if frontier {
                    self.next_cursor = page.next_cursor;
                }
            }
            Err(error) if frontier => {
                if self.loaded {
                    if append {
                        self.note = Some(format!("Couldn't load more: {error}").into());
                    }
                } else {
                    self.error = Some(error.into());
                }
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod pagination_tests {
    use super::*;
    use core::prelude::v1::test;

    fn page(items: &[(&str, &str)], next: Option<&str>) -> Page {
        Page {
            items: items
                .iter()
                .map(|(id, title)| Item {
                    id: (*id).into(),
                    kind: "session_finished".into(),
                    group: "my_sessions".into(),
                    subject_text: (*title).into(),
                    subject_type: "session".into(),
                    subject_id: (*id).into(),
                    sources: Vec::new(),
                    count: 1,
                    read: false,
                    updated_at: "2026-11-10T00:00:00Z".into(),
                })
                .collect(),
            next_cursor: next.map(str::to_owned),
        }
    }
    fn answer(state: &mut InboxState, request: &PageRequest, items: &[(&str, &str)], next: Option<&str>) {
        state.received(request, Ok(Some(page(items, next))));
    }
    fn first_page() -> InboxState {
        let mut state = InboxState::new(String::new());
        let first = state.begin(None);
        answer(&mut state, &first, &[("first", "First")], Some("a"));
        state
    }

    #[test]
    fn cached_a_then_b_then_late_fresh_a_keeps_the_furthest_cursor_and_page_count() {
        let mut state = first_page();
        let a = state.begin(Some("a".into()));
        answer(&mut state, &a, &[("a", "Cached A")], Some("b"));
        let b = state.begin(Some("b".into()));
        answer(&mut state, &b, &[("b", "Cached B")], Some("c"));
        answer(&mut state, &a, &[("a", "Fresh A")], Some("stale-b"));
        assert_eq!(state.next_cursor.as_deref(), Some("c"));
        assert_eq!(state.pages, 3);
        assert!(!state.loading_more);
        assert_eq!(
            state
                .items
                .iter()
                .find(|item| item.id == "a")
                .map(|item| item.subject_text.as_str()),
            Some("Fresh A")
        );
        assert!(state.items.iter().any(|item| item.id == "b"));
        answer(&mut state, &b, &[("b", "Fresh B")], Some("fresh-c"));
        assert_eq!(state.next_cursor.as_deref(), Some("fresh-c"));
        assert_eq!(state.pages, 3);
        assert_eq!(state.items.len(), 3);
    }

    #[test]
    fn an_earlier_page_refresh_does_not_finish_a_later_load_more() {
        let mut state = first_page();
        let a = state.begin(Some("a".into()));
        answer(&mut state, &a, &[("a", "Cached A")], Some("b"));
        let b = state.begin(Some("b".into()));
        assert!(state.loading_more);
        answer(&mut state, &a, &[("a", "Fresh A")], Some("stale-b"));
        assert!(state.loading_more);
        assert_eq!(state.next_cursor.as_deref(), Some("b"));
        answer(&mut state, &b, &[("b", "B")], None);
        assert!(!state.loading_more);
        assert_eq!(state.next_cursor, None);
        assert_eq!(state.pages, 3);
    }

    #[test]
    fn a_superseded_first_page_read_cannot_replace_its_successor() {
        let mut state = InboxState::new(String::new());
        let old = state.begin(None);
        let current = state.begin(None);
        answer(&mut state, &current, &[("new", "New")], Some("a"));
        answer(&mut state, &old, &[("old", "Old")], Some("wrong"));
        assert_eq!(
            state.items.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(),
            ["new"]
        );
        assert_eq!(state.next_cursor.as_deref(), Some("a"));
        assert_eq!(state.pages, 1);
    }

    #[test]
    fn switching_filters_away_and_back_invalidates_old_reads_of_the_same_filter() {
        let mut state = InboxState::new(String::new());
        let old_all = state.begin(None);
        state.select_filter(Filter::Unread);
        let unread = state.begin(None);
        state.select_filter(Filter::All);
        let all = state.begin(None);
        answer(&mut state, &old_all, &[("old", "Old All")], Some("wrong"));
        answer(&mut state, &unread, &[("unread", "Unread")], None);
        assert!(!state.loaded);
        assert!(state.items.is_empty());
        answer(&mut state, &all, &[("all", "Current All")], None);
        assert_eq!(state.items[0].id, "all");
        assert_eq!(state.pages, 1);
    }

    #[test]
    fn refreshing_the_first_page_preserves_loaded_tail_pages_and_their_cursor() {
        let mut state = first_page();
        let a = state.begin(Some("a".into()));
        answer(&mut state, &a, &[("a", "A")], Some("b"));
        let refresh = state.begin(None);
        answer(&mut state, &refresh, &[("first", "Updated first")], Some("new-a"));
        assert_eq!(state.next_cursor.as_deref(), Some("b"));
        assert_eq!(state.pages, 2);
        assert!(state.items.iter().any(|item| item.id == "a"));
        assert_eq!(state.items[0].subject_text, "Updated first");
    }

    #[test]
    fn retry_and_two_callbacks_count_a_cursor_only_once() {
        let mut state = first_page();
        let failed = state.begin(Some("a".into()));
        state.received(&failed, Err("offline".into()));
        assert!(!state.loading_more);
        assert_eq!(state.pages, 1);
        let retry = state.begin(Some("a".into()));
        answer(&mut state, &retry, &[("a", "Cached A")], Some("b"));
        state.received(&failed, Err("late failure".into()));
        answer(&mut state, &retry, &[("a", "Fresh A")], Some("fresh-b"));
        assert_eq!(state.pages, 2);
        assert_eq!(state.items.len(), 2);
        assert_eq!(state.next_cursor.as_deref(), Some("fresh-b"));
        assert!(!state.loading_more);
    }

    #[test]
    fn an_old_unavailable_reply_cannot_clear_a_newer_pending_page() {
        let mut state = first_page();
        let a = state.begin(Some("a".into()));
        answer(&mut state, &a, &[("a", "A")], Some("b"));
        let b = state.begin(Some("b".into()));
        state.received(&a, Ok(None));
        assert!(state.loading_more);
        assert!(!state.unavailable);
        assert_eq!(state.next_cursor.as_deref(), Some("b"));
        answer(&mut state, &b, &[("b", "B")], Some("c"));
        assert_eq!(state.pages, 3);
    }

    #[test]
    fn read_all_reads_every_loaded_item_and_names_only_the_unread() {
        let mut state = first_page();
        let a = state.begin(Some("a".into()));
        answer(&mut state, &a, &[("a", "A")], None);
        state.items[0].read = true;
        state.note = Some("old".into());
        assert_eq!(state.read_all(), ["a"]);
        assert!(state.items.iter().all(|item| item.read));
        assert_eq!(state.note, None);
        assert!(state.read_all().is_empty());
    }

    #[test]
    fn the_latest_unavailable_reply_invalidates_pending_reads() {
        let mut state = first_page();
        let a = state.begin(Some("a".into()));
        let refresh = state.begin(None);
        state.received(&refresh, Ok(None));
        answer(&mut state, &a, &[("a", "Stale A")], Some("b"));
        assert!(state.unavailable);
        assert!(state.items.is_empty());
        assert_eq!(state.next_cursor, None);
        assert_eq!(state.pages, 0);
        assert!(!state.loading_more);
    }
}
