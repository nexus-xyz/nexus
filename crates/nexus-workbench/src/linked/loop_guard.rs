//! The loop guard's count ([`crate::Limits::loop_guard`]): which waits count as empty.
//!
//! A wait lasts at most a minute, so a child that works for half an hour gives its parent many waits with no result.
//! Those waits are not a loop: the child is at work. A wait counts as empty only when no child it covered logged an
//! event since the parent's previous wait (or since this wait began, for the first one). A parent that keeps waiting
//! on children that are done, idle or blocked still reaches the guard.
//!
//! A cloud child logs its events on its machine, so its wait reads their seqs from Gateway ([`CloudSeen`]). A wait on
//! local and cloud children counts once, when both have answered.

use super::results::WaitAnswer;
use super::{Tree, Workbench};
use std::collections::HashMap;

/// The last event seq of each child a wait covers, by child id.
pub(super) type Marks = HashMap<String, i64>;

/// What a wait saw of the children it covered: what its count needs once it ended.
pub(super) struct Waited {
    pub(super) root: String,
    pub(super) baseline: Marks,
    pub(super) marks: Marks,
}

/// What a wait read of its cloud children.
#[derive(Debug, Default)]
pub(super) struct CloudSeen {
    /// The seq of each one's last event when the wait first read it, and when it last did.
    pub(super) first: Marks,
    pub(super) last: Marks,
    /// One is at work and its events can't be read: its machine starts, or sends no history. That is no loop.
    pub(super) unread: bool,
}

impl Workbench {
    /// Counts a wait of `parent_id` that ended with `answer`, and shows the pause when it reached the limit.
    pub(super) fn count_wait(&self, parent_id: &str, answer: &WaitAnswer, waited: Waited, cloud: &CloudSeen) {
        let Waited {
            root,
            mut baseline,
            mut marks,
        } = waited;
        let mut paused = false;
        if !answer.superseded {
            let mut trees = self.trees();
            // A pause holds until the person writes: a later event does not lift it.
            if !self.paused_in(&trees, &root) {
                let tree = trees.entry(root.clone()).or_default();
                let seen = tree.marks.get(parent_id);
                for (child, first) in &cloud.first {
                    let before = seen.and_then(|seen| seen.get(child)).unwrap_or(first);
                    baseline.insert(child.clone(), *before);
                }
                marks.extend(cloud.last.clone());
                let moved = !answer.results.is_empty() || cloud.unread;
                tree.count_wait(parent_id, &baseline, marks, moved);
                paused = self.paused_in(&trees, &root);
            }
            if paused {
                self.clear_tree_result_resumes(&root);
            }
        }
        // The wait that reached the limit pauses the whole tree: every session in it shows the pause.
        if paused {
            self.emit_tree(&root);
        } else {
            self.emit_summary(parent_id);
        }
    }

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
