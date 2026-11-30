//! Explicit reports a subsession queues for its parent.

use super::results::{FORGED, MAX_MESSAGE, RESULTS_HEADER, fits_result_message};
use super::{OrchCode, OrchError, refuse};
use crate::Workbench;

impl Workbench {
    /// Queues a report even while the tree is paused. The result paths decide when the parent can read it.
    pub fn report_to_parent(&self, child_id: &str, text: &str) -> Result<(), OrchError> {
        if text.is_empty() || text.len() > MAX_MESSAGE || !fits_result_message(text) {
            return refuse(
                OrchCode::BadInput,
                format!("A report must have 1 to {MAX_MESSAGE} bytes after escaping for the result frame."),
            );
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
