//! The loop guard's count ([`crate::Limits::loop_guard`]): which waits count as empty.
//!
//! A wait lasts at most a minute, so a child that works for half an hour gives its parent many waits with no result.
//! Those waits are not a loop: the child is at work. A wait counts as empty only when no child it covered logged an
//! event since the parent's previous wait (or since this wait began, for the first one). A parent that keeps waiting
//! on children that are done, idle or blocked still reaches the guard.

use super::{Limits, Tree, Workbench, reached};
use std::collections::HashMap;

/// The last event seq of each child a wait covers, by child id.
pub(super) type Marks = HashMap<String, i64>;

impl Workbench {
    /// The seqs a wait of `parent_id` on `covered` compares with when it ends: what the parent's previous wait saw,
    /// and the current seq for a child it did not cover.
    pub(super) fn wait_baseline(&self, root: &str, parent_id: &str, covered: &[String]) -> Marks {
        let seen = self
            .trees()
            .get(root)
            .and_then(|tree| tree.marks.get(parent_id).cloned())
            .unwrap_or_default();
        covered
            .iter()
            .map(|child| {
                let seq = seen.get(child).copied().unwrap_or_else(|| self.last_seq(child));
                (child.clone(), seq)
            })
            .collect()
    }

    /// Whether the messages waiting in the tree of `root` stay in their inboxes: the spend cap or empty waits paused it.
    /// The limit on automatic turns alone does not hold them, because each was counted when it was sent.
    pub(super) fn tree_holds_inbox(&self, root: &str) -> bool {
        let limits = self.config().orchestration;
        self.trees().get(root).is_some_and(|tree| tree.stuck(&limits))
    }

    /// The current seqs of the children in `baseline`.
    pub(super) fn wait_marks(&self, baseline: &Marks) -> Marks {
        baseline
            .keys()
            .map(|child| (child.clone(), self.last_seq(child)))
            .collect()
    }

    fn last_seq(&self, child: &str) -> i64 {
        self.reader().latest_event_seq(child).unwrap_or_else(|error| {
            eprintln!("nexus-workbench: {child}: {error}");
            0
        })
    }
}

impl Tree {
    /// The spend cap or empty waits paused the tree.
    pub(super) fn stuck(&self, limits: &Limits) -> bool {
        self.trip.is_some()
            || self
                .idle_waits
                .values()
                .any(|n| reached(limits.max_idle_waits, *n as usize))
    }

    /// Counts a wait of `parent` that ended, not superseded. A wait that brought a result, or one in which a covered
    /// child logged an event, starts the count again. Any other wait adds one.
    pub(super) fn count_wait(&mut self, parent: &str, baseline: &Marks, marks: Marks, results: bool) {
        let progressed = marks
            .iter()
            .any(|(child, seq)| baseline.get(child).is_none_or(|before| seq > before));
        let count = self.idle_waits.entry(parent.into()).or_default();
        if results || progressed {
            *count = 0;
        } else {
            *count += 1;
        }
        self.marks.insert(parent.into(), marks);
    }
}

#[cfg(test)]
#[path = "loop_guard_tests.rs"]
mod tests;
