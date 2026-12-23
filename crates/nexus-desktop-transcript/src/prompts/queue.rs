//! The tool requests waiting above a Code session's composer, and which one is open. Every decision targets its
//! original request. The app draws the queue and sends the answers.

use std::collections::{HashMap, HashSet};

use gpui_kit::ScrollHandle;

use super::words::tool_request;
use crate::agent_questions::{PLAN_TOOL, QUESTION_TOOL};
use crate::read::Block;

/// The tool requests waiting on the person, and which one is open.
#[derive(Default)]
pub struct PermissionQueue {
    open: Option<String>,
    /// The notification's request, while its session history loads.
    review_request: Option<String>,
    scroll_selected: std::cell::Cell<bool>,
    /// The selected row's index in the displayed scroll body, including any intervening controls.
    selected_row: std::cell::Cell<Option<usize>>,
    /// Requests whose answer is on its way.
    busy: HashSet<String>,
    settled: HashSet<String>,
    seen: HashSet<String>,
    errors: HashMap<String, String>,
    initialized: bool,
    pub collapsed: bool,
    pub reviewing: bool,
    /// The pane is too short for an open card (set by the drawing).
    pub compact: std::cell::Cell<bool>,
    pub keep_focus: bool,
    /// "Deny with a reason…" opened the reason field under the open request; TR-X2: the reason follows Deny.
    pub noting: bool,
    /// The list of requests while reviewing.
    pub scroll: ScrollHandle,
}

impl PermissionQueue {
    pub fn pending<'a>(&self, blocks: &'a [Block]) -> Vec<&'a Block> {
        blocks
            .iter()
            .filter(|block| tool_request(block).is_some_and(|id| !self.settled.contains(id)))
            .collect()
    }

    pub fn selected<'a>(&self, blocks: &'a [Block]) -> Option<&'a Block> {
        if self.collapsed || (self.compact.get() && !self.reviewing) {
            return None;
        }
        self.pending(blocks)
            .into_iter()
            .find(|block| tool_request(block) == self.open.as_deref())
    }

    /// Questions and plans retain their existing dock priority over tool decisions. One whose answer landed, or that the
    /// agent no longer waits on, gives way while its log catches up.
    pub fn current<'a>(&self, blocks: &'a [Block]) -> Option<&'a Block> {
        match self.waiting(blocks) {
            Some(block @ Block::Approval { tool, .. }) if tool == QUESTION_TOOL || tool == PLAN_TOOL => Some(block),
            _ => self.selected(blocks),
        }
    }

    /// The request the agent waits on, if any: the latest unanswered one, past those settled here
    /// ([`pending_approval`](crate::read::pending_approval) without them).
    pub fn waiting<'a>(&self, blocks: &'a [Block]) -> Option<&'a Block> {
        blocks
            .iter()
            .rev()
            .find(|block| open_request(block).is_some_and(|id| !self.settled.contains(id)))
    }

    /// Open the notified tool request as soon as its row is available.
    pub fn review(&mut self, id: String, blocks: &[Block]) {
        self.review_request = Some(id);
        self.follow(blocks);
    }

    pub fn open(&self) -> Option<&str> {
        self.open.as_deref()
    }

    pub fn select(&mut self, id: Option<String>) {
        if self.open != id {
            self.open = id;
            self.noting = false;
            self.selected_row.set(None);
            self.scroll_selected.set(self.open.is_some());
        }
    }

    /// Track the displayed row and place it in view when the selection changes.
    pub fn layout_selected_row(&self, row: Option<usize>) {
        self.selected_row.set(row);
        if let Some(row) = row
            && self.scroll_selected.take()
        {
            self.scroll.scroll_to_top_of_item(row);
        }
    }

    /// An Allow for an offscreen row reveals it first. Only a subsequent press can answer.
    pub fn reveal_before_allow(&self, id: &str) -> bool {
        if self.open() != Some(id) || self.collapsed || self.compact.get() {
            return false;
        }
        if let Some(row) = self.selected_row.get().and_then(|row| self.scroll.bounds_for_item(row)) {
            let viewport = self.scroll.bounds();
            let offset = self.scroll.offset().y;
            if viewport.size.height > gpui_kit::px(0.)
                && row.top() + offset < viewport.bottom()
                && row.bottom() + offset > viewport.top()
            {
                return true;
            }
        }
        self.scroll_selected.set(true);
        false
    }

    /// Whether the reason field belongs to this request.
    pub fn notes_request(&self, id: &str) -> bool {
        self.noting && self.open.as_deref() == Some(id)
    }

    pub fn follow(&mut self, blocks: &[Block]) {
        let ids: HashSet<_> = blocks.iter().filter_map(open_request).map(str::to_owned).collect();
        self.busy.retain(|id| ids.contains(id));
        self.settled.retain(|id| ids.contains(id));
        self.errors.retain(|id, _| ids.contains(id));
        let pending = self.pending(blocks);
        // A request that just arrived opens when none is open; one the person closed stays closed.
        let arrived = pending
            .iter()
            .filter_map(|block| tool_request(block))
            .find(|id| !self.seen.contains(*id))
            .map(str::to_owned);
        self.seen = pending
            .iter()
            .filter_map(|block| tool_request(block))
            .map(str::to_owned)
            .collect();
        let has_row = |id: &str| pending.iter().any(|block| tool_request(block) == Some(id));
        let next = if let Some(id) = self.review_request.as_deref().filter(|id| has_row(id)) {
            self.collapsed = false;
            self.reviewing = true;
            self.scroll_selected.set(true);
            Some(id.to_owned())
        } else if self.initialized && self.open.is_none() {
            arrived
        } else if !self.initialized || self.open().is_some_and(|id| !has_row(id)) {
            pending.first().and_then(|block| tool_request(block)).map(str::to_owned)
        } else {
            self.open.clone()
        };
        if self.review_request.as_deref().is_some_and(|id| {
            blocks
                .iter()
                .any(|block| matches!(block, Block::Approval { request_id, .. } if request_id == id))
        }) {
            self.review_request = None;
        }
        self.initialized = !pending.is_empty();
        self.select(next);
        if !self.initialized {
            self.reviewing = false;
            self.keep_focus = false;
        }
    }

    /// Start answering `id`, a tool request, question or plan: false when it is not pending or already on its way.
    pub fn begin(&mut self, blocks: &[Block], id: &str) -> bool {
        if self.settled.contains(id) || !blocks.iter().any(|block| open_request(block) == Some(id)) {
            return false;
        }
        if !self.busy.insert(id.to_string()) {
            return false;
        }
        self.errors.remove(id);
        true
    }

    /// The answer to `id` landed (or failed, with why). A refusal because the agent no longer waits on it settles it
    /// too: no answer can reach it, and the event that ended it may still be on its way, or lost.
    pub fn finish(&mut self, id: String, result: Result<(), String>) {
        self.keep_focus = true;
        self.busy.remove(&id);
        match result {
            Err(error) if !nexus_session_types::event::request_gone(&error) => {
                self.errors.insert(id, error);
            }
            _ => {
                if self.open() == Some(&id) {
                    self.noting = false;
                }
                self.settled.insert(id);
            }
        }
    }

    /// Whether the answer to `id` is on its way.
    pub fn is_busy(&self, id: &str) -> bool {
        self.busy.contains(id)
    }

    /// Why the last answer to `id` failed.
    pub fn error(&self, id: &str) -> Option<&String> {
        self.errors.get(id)
    }
}

/// Any request the agent waits on, a question or plan included: its id.
fn open_request(block: &Block) -> Option<&str> {
    match block {
        Block::Approval {
            request_id,
            answer: None,
            ..
        } => Some(request_id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_session_types::event::Decision;
    use serde_json::json;
    fn request(id: &str, command: &str) -> Block {
        Block::Approval {
            request_id: id.into(),
            tool: "Bash".into(),
            summary: command.into(),
            description: None,
            input: json!({"command":command,"cwd":"/work"}),
            suggestions: vec![],
            answer: None,
            moved: false,
            message: None,
        }
    }
    #[test]
    fn review_waits_for_the_notification_request_and_opens_it() {
        let mut queue = PermissionQueue::default();
        queue.review("second".into(), &[]);
        queue.follow(&[request("first", "cargo fmt")]);
        assert_eq!(queue.open.as_deref(), Some("first"));
        let blocks = [request("first", "cargo fmt"), request("second", "cargo test")];
        queue.follow(&blocks);
        assert_eq!(queue.selected(&blocks).and_then(tool_request), Some("second"));
        assert!(queue.reviewing);
    }

    #[test]
    fn decisions_remain_bound_to_the_original_request() {
        let mut queue = PermissionQueue::default();
        let blocks = vec![request("one", "echo one"), request("two", "echo two")];
        queue.follow(&blocks);
        assert_eq!(queue.pending(&blocks).len(), 2);
        assert!(queue.begin(&blocks, "one"));
        assert!(!queue.begin(&blocks, "one"));
        assert!(!queue.begin(&blocks, "missing"));
        queue.finish("one".into(), Ok(()));
        queue.follow(&blocks);
        assert_eq!(queue.pending(&blocks).len(), 1);
        assert_eq!(queue.open.as_deref(), Some("two"));
        assert!(!queue.begin(&blocks, "one"));
    }
    #[test]
    fn failed_and_cancelled_requests_do_not_resolve_other_rows() {
        let mut queue = PermissionQueue::default();
        let mut blocks = vec![request("one", "echo one"), request("two", "echo two")];
        queue.follow(&blocks);
        assert!(queue.begin(&blocks, "one"));
        queue.finish("one".into(), Err("offline".into()));
        assert!(queue.begin(&blocks, "one"));
        if let Block::Approval { answer, .. } = &mut blocks[0] {
            *answer = Some(Decision::Deny)
        }
        queue.follow(&blocks);
        assert!(!queue.begin(&blocks, "one"));
        assert_eq!(queue.open.as_deref(), Some("two"));
    }
    #[test]
    fn questions_and_plans_stay_outside_the_tool_queue() {
        let mut question = request("question", "");
        if let Block::Approval { tool, .. } = &mut question {
            *tool = QUESTION_TOOL.into();
        }
        let mut plan = request("plan", "");
        if let Block::Approval { tool, .. } = &mut plan {
            *tool = PLAN_TOOL.into();
        }
        let blocks = vec![request("command", "echo hello"), question, plan];
        let mut queue = PermissionQueue::default();
        queue.follow(&blocks);
        assert_eq!(queue.pending(&blocks).len(), 1);
        assert_eq!(queue.open.as_deref(), Some("command"));
        assert!(matches!(queue.current(&blocks), Some(Block::Approval { tool, .. }) if tool == PLAN_TOOL));
        assert!(matches!(queue.current(&blocks[..2]), Some(Block::Approval { tool, .. }) if tool == QUESTION_TOOL));
        assert!(
            matches!(queue.current(&blocks[..1]), Some(Block::Approval { request_id, .. }) if request_id == "command")
        );
        queue.open = None;
        queue.follow(&blocks);
        assert!(queue.selected(&blocks).is_none(), "a collapsed request stays collapsed");
    }

    // The agent moved on but the event that ended its question never reached this computer: Skip was refused with
    // "already answered", and the card stayed over the composer for good.
    #[test]
    fn a_question_the_agent_no_longer_waits_on_gives_way_when_its_answer_is_refused() {
        let mut question = request("question", "");
        if let Block::Approval { tool, .. } = &mut question {
            *tool = QUESTION_TOOL.into();
        }
        let blocks = vec![request("command", "echo hello"), question];
        let mut queue = PermissionQueue::default();
        queue.follow(&blocks);
        assert!(queue.begin(&blocks, "question"));
        queue.finish("question".into(), Err("The server refused: offline".into()));
        assert!(
            queue.error("question").is_some(),
            "another failure keeps the card, with why"
        );
        assert!(queue.begin(&blocks, "question"));
        queue.finish(
            "question".into(),
            Err(format!(
                "The server refused: {}",
                nexus_session_types::event::REQUEST_GONE
            )),
        );
        queue.follow(&blocks);
        assert!(!queue.begin(&blocks, "question"));
        assert!(matches!(queue.waiting(&blocks), Some(Block::Approval { request_id, .. }) if request_id == "command"));
        assert!(matches!(queue.current(&blocks), Some(Block::Approval { request_id, .. }) if request_id == "command"));
    }

    #[test]
    fn a_new_request_opens_when_none_is_open() {
        let mut queue = PermissionQueue::default();
        let mut blocks = vec![request("one", "echo one")];
        queue.follow(&blocks);
        queue.open = None;
        queue.follow(&blocks);
        assert_eq!(queue.open, None, "a request the person closed stays closed");
        blocks.push(request("two", "echo two"));
        queue.follow(&blocks);
        assert_eq!(queue.open.as_deref(), Some("two"));
    }

    #[test]
    fn collapsed_group_preserves_requests_without_exposing_hidden_approval_keys() {
        let mut queue = PermissionQueue::default();
        let mut blocks = vec![request("one", "echo one")];
        queue.follow(&blocks);
        queue.collapsed = true;
        blocks.push(request("two", "echo two"));
        queue.follow(&blocks);
        assert_eq!(queue.pending(&blocks).len(), 2);
        assert!(queue.current(&blocks).is_none());
        assert_eq!(queue.open.as_deref(), Some("one"));
        queue.collapsed = false;
        queue.compact.set(true);
        assert!(
            queue.current(&blocks).is_none(),
            "short panes must not approve hidden requests"
        );
        queue.reviewing = true;
        assert!(
            queue.current(&blocks).is_some(),
            "full-height review restores the existing request"
        );
    }

    #[test]
    fn settling_a_request_preserves_group_collapse_and_does_not_arm_next_focus() {
        let mut queue = PermissionQueue::default();
        let blocks = vec![request("one", "echo one"), request("two", "echo two")];
        queue.follow(&blocks);
        queue.collapsed = true;
        queue.finish("one".into(), Ok(()));
        queue.follow(&blocks);
        assert!(queue.collapsed);
        assert!(queue.keep_focus);
        assert_eq!(queue.pending(&blocks).len(), 1);
        assert_eq!(queue.open.as_deref(), Some("two"));
        assert!(queue.selected(&blocks).is_none());
    }
}
