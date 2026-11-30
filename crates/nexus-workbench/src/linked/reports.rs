//! Explicit reports a subsession queues for its parent.

use super::results::{FORGED, RESULTS_HEADER};
use super::{MAX_PROMPT, OrchCode, OrchError, refuse};
use crate::Workbench;

impl Workbench {
    /// Queues a report even while the tree is paused. The result paths decide when the parent can read it.
    pub fn report_to_parent(&self, child_id: &str, text: &str) -> Result<(), OrchError> {
        if !(1..=MAX_PROMPT).contains(&text.chars().count()) {
            return refuse(OrchCode::BadInput, "A report has 1 to 32000 characters.");
        }
        if text.trim_start().starts_with(RESULTS_HEADER) {
            return refuse(OrchCode::BadInput, FORGED);
        }
        let Some(child) = self
            .reader()
            .thread(child_id)?
            .filter(|child| self.in_scope(&child.scope))
        else {
            return refuse(
                OrchCode::OrgMismatch,
                "That session is not in the organization Nexus is signed in to.",
            );
        };
        let Some(parent) = child.summary.parent_thread_id else {
            return refuse(OrchCode::NoParent, "This session has no parent.");
        };
        if !self.store().add_linked_report(child_id, &parent, text)? {
            return refuse(OrchCode::NoParent, "This session has no parent.");
        }
        self.child_moved(child_id);
        Ok(())
    }
}
