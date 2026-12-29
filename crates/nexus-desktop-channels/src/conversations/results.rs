//! A result opens in its own thread. The query, scope and list position
//! survive a visit to the match, including on narrow windows.
use super::{Channels, Context, Destination, Mode, Scope, Window};
use gpui_kit::{App, ScrollStrategy};
use nexus_board_client::Message;

impl Channels {
    pub(crate) fn reading_destination(&self) -> bool {
        match self.conversations.mode {
            None | Some(Mode::Profile) => true,
            Some(Mode::Search | Mode::Threads) => self.conversations.preview,
            Some(Mode::People | Mode::Unread) => false,
        }
    }

    /// Keyboard events can arrive after a resize has hidden one of the two editors.
    pub(crate) fn showing_pane(&self, pane: crate::Pane) -> bool {
        if self.link.expanded || !self.reading_destination() {
            return false;
        }
        let active = pane == self.active_pane();
        match self.conversations.mode {
            Some(Mode::Profile) => active && self.split.visible,
            Some(Mode::Search | Mode::Threads) => active,
            Some(_) => false,
            None if self.nexus.open => active && self.split.visible,
            None => active || (pane == crate::Pane::Channel && self.split.visible),
        }
    }

    pub(crate) fn close_panel_or_preview(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.conversations.preview && (self.conversations.mode == Some(Mode::Threads) || !self.split.visible) {
            self.conversations.preview = false;
            if self.conversations.mode == Some(Mode::Search) {
                self.conversations.input.update(cx, |input, cx| input.focus(w, cx));
            }
            cx.notify();
        } else {
            self.change_panel(None, w, cx);
        }
    }

    pub(crate) fn preview_thread(&mut self, to: Destination, w: &mut Window, cx: &mut Context<Self>) {
        if self.writing.is_some() || to.root.is_none() || !self.connected() {
            return;
        }
        self.conversations.preview = true;
        self.mark_read(&to, cx);
        if self.destination != to {
            self.select(to, w, cx);
            self.refresh(w, cx);
        } else {
            self.jump_to_match();
        }
        if self.conversations.mode == Some(Mode::Threads) {
            self.reconcile_activity(cx);
        }
        if self.conversations.mode == Some(Mode::Threads) || !self.split.visible {
            self.focus_current(w, cx);
        }
        cx.notify();
    }

    /// The search service returns the exact message, while the thread endpoint only
    /// returns the latest page. Keep the two visually distinct when there is a gap.
    pub(crate) fn earlier_match(&self) -> Option<&Message> {
        let root = self.thread.first()?;
        let selected = self.conversations.matched.as_ref()?;
        if self.thread.len() <= crate::feed::REPLIES as usize || self.thread.iter().any(|m| &m.id == selected) {
            return None;
        }
        self.conversations
            .results
            .as_ref()?
            .messages
            .iter()
            .find(|m| &m.id == selected && !m.deleted && m.channel == root.channel && m.re.as_ref() == Some(&root.id))
    }

    pub(crate) fn reveal_message(&mut self, id: String) {
        self.conversations.matched = Some(id);
        self.conversations.pending_jump = true;
        self.origin_expanded = false;
        if self.replies.item_count() > 0 {
            self.replies.remeasure_items(0..1);
        }
        self.jump_to_match();
    }

    pub(crate) fn jump_to_match(&mut self) {
        if !self.conversations.pending_jump {
            return;
        }
        if self.destination.root.is_none() {
            if let Some(index) = self
                .roots
                .iter()
                .position(|row| Some(&row.message.id) == self.conversations.matched.as_ref())
            {
                self.timeline.scroll_to_reveal_item(index);
                self.conversations.pending_jump = false;
            }
            return;
        }
        if self.thread.is_empty() {
            return;
        }
        if let Some(index) = self
            .thread
            .iter()
            .position(|m| Some(&m.id) == self.conversations.matched.as_ref())
        {
            self.origin_expanded = index == 0;
            self.replies.scroll_to_reveal_item(index);
            self.conversations.pending_jump = false;
        } else if self.earlier_match().is_some() {
            self.replies.scroll_to_reveal_item(0);
            self.conversations.pending_jump = false;
        }
    }

    pub(crate) fn refresh_hit(&mut self, m: &Message) {
        let panel = &mut self.conversations;
        let Some(results) = &mut panel.results else { return };
        let Some(i) = results
            .messages
            .iter()
            .position(|hit| hit.id == m.id && hit.channel == m.channel && hit.version < m.version)
        else {
            return;
        };
        if m.deleted || panel.matcher.as_ref().is_some_and(|matcher| !matcher.is_match(&m.text)) {
            results.messages.remove(i);
            if panel.matched.as_ref() == Some(&m.id) {
                panel.matched = None;
                panel.pending_jump = false;
                if self.replies.item_count() > 0 {
                    self.replies.remeasure_items(0..1);
                }
            }
            let last = self.matches().count().saturating_sub(1);
            self.conversations.highlighted = self.conversations.highlighted.min(last);
        } else {
            results.messages[i] = m.clone();
        }
    }

    pub(super) fn matches_scope(&self, m: &Message) -> bool {
        if m.deleted {
            return false;
        }
        match self.conversations.scope {
            Scope::Workspace => true,
            Scope::Here => self.conversations.origin.as_ref() == Some(&m.channel),
            Scope::Direct => self.directory.room(&m.channel).is_some(),
        }
    }

    pub(super) fn matches(&self) -> impl Iterator<Item = &Message> {
        self.conversations
            .results
            .iter()
            .flat_map(|r| r.messages.iter())
            .filter(|m| self.matches_scope(m))
    }

    pub(super) fn open_match(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing.is_some() || self.conversations.mode != Some(Mode::Search) || !self.connected() {
            return;
        }
        let target = self.matches().nth(index).map(|m| {
            (
                m.channel.clone(),
                m.re.clone().unwrap_or_else(|| m.id.clone()),
                m.id.clone(),
            )
        });
        let Some((path, root, id)) = target else { return };
        if path.starts_with("dm/") && self.directory.room(&path).is_none() {
            self.conversations.error = Some("Refresh the conversation list before opening this direct message.".into());
            cx.notify();
            return;
        }
        self.conversations.highlighted = index;
        self.preview_thread(
            Destination {
                path: Some(path),
                root: Some(root),
            },
            window,
            cx,
        );
        self.reveal_message(id);
        if self.split.visible {
            self.conversations.input.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    pub(super) fn move_match(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.matches().count();
        if count == 0 {
            return;
        }
        let panel = &mut self.conversations;
        panel.highlighted = (panel.highlighted + if down { 1 } else { count - 1 }) % count;
        panel.scroll.scroll_to_item(panel.highlighted, ScrollStrategy::Nearest);
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn change_scope(&mut self, scope: Scope, w: &mut Window, cx: &mut Context<Self>) {
        let panel = &mut self.conversations;
        panel.scope = scope;
        panel.highlighted = 0;
        panel.scroll.scroll_to_item(0, ScrollStrategy::Top);
        panel.input.update(cx, |input, cx| input.focus(w, cx));
        cx.notify();
    }

    pub(crate) fn filter_peers(&mut self, cx: &App) {
        if self.conversations.mode != Some(Mode::People) {
            return;
        }
        let Some(session) = &self.session else { return };
        let filter = self
            .conversations
            .input
            .read(cx)
            .value()
            .trim()
            .trim_start_matches('@')
            .to_lowercase();
        let mut peers: Vec<_> = session
            .people
            .iter()
            .filter(|(id, name)| {
                filter.is_empty()
                    || name.to_lowercase().contains(&filter)
                    || session
                        .handles
                        .get(*id)
                        .is_some_and(|h| h.to_lowercase().contains(&filter))
            })
            .map(|(id, _)| id.clone())
            .collect();
        peers.sort_by_cached_key(|id| session.people[id].to_lowercase());
        self.conversations.peers = peers;
        self.conversations.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn a_hit_before_the_loaded_page_is_separate_and_disappears_on_delete(cx: &mut TestAppContext) {
        crate::init_test_window(cx);
        let (board, cx) = cx.add_window_view(|w, cx| Channels::new(None, w, cx));
        board.update(cx, |v, _| {
            let root: Message = serde_json::from_value(serde_json::json!({
                "id":"1", "channel":"design", "text":"Icons",
                "by":{"actor":"nexus:user:m","principal":"nexus:user:m"},
                "createdAt":"2026-12-11T10:00:00Z", "version":1,"revision":1
            }))
            .unwrap();
            let mut hit = root.clone();
            hit.id = "2".into();
            hit.text = "32 px".into();
            hit.re = Some(root.id.clone());
            v.destination = Destination {
                path: Some(root.channel.clone()),
                root: Some(root.id.clone()),
            };
            v.thread.push(root);
            for i in 0..crate::feed::REPLIES {
                let mut reply = hit.clone();
                reply.id = (i + 3).to_string();
                reply.text = "Later reply".into();
                v.thread.push(reply);
            }
            v.replies.reset(v.thread.len());
            v.conversations.results = Some(nexus_board_client::SearchResults {
                messages: vec![hit.clone()],
                slack: None,
            });
            v.reveal_message(hit.id.clone());
            assert_eq!(v.earlier_match(), Some(&hit));
            assert!(!v.conversations.pending_jump);
            assert_eq!(v.thread[1].id, "3");
            hit.deleted = true;
            hit.version += 1;
            v.refresh_hit(&hit);
            assert_eq!(v.matches().count(), 0);
            assert!(v.earlier_match().is_none());
            assert!(v.conversations.matched.is_none());
        });
    }
}
