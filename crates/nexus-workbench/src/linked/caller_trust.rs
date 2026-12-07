//! Which sessions may start or schedule other sessions. A session in a project the person has not trusted, or in a
//! worktree checked out from someone else's pull request, may be reading text the person never vouched for. Such a
//! session can't start subsessions (`start_session`) or add schedules (`schedule_session`), so text in it can't reach
//! a trusted project or run again later on its own.
//!
//! A trusted project's own worktree whose Claude settings differ from the project folder's still starts with the
//! project's settings off (`claude_trust::launch`), but it may start sessions: the difference says which settings
//! load, not who wrote the text the session reads, and each child gets the same launch check in its own worktree.

use super::{OrchCode, OrchError, refuse};
use crate::Workbench;
use crate::store::ThreadRecord;

/// The project is gone.
const GONE: &str = "This session's project is no longer open in Nexus, so it can't start or schedule other \
                    sessions. The person can open the project again, or start a session from Nexus.";

/// The project was never trusted, or the answer does not read.
const NOT_ANSWERED: &str = "This session's project is not trusted in Nexus yet, so it can't start or schedule \
                            other sessions. To trust it, the person right-clicks the project in the Nexus sidebar \
                            and chooses Trust project.";

/// The person chose Don't trust.
const NOT_TRUSTED: &str = "The person chose not to trust this session's project in Nexus, so it can't start or \
                           schedule other sessions. The person can start a session from Nexus, or trust the \
                           project: right-click it in the Nexus sidebar and choose Trust project.";

/// A review worktree.
const REVIEW: &str = "This session reviews someone else's pull request, so it can't start or schedule other \
                      sessions. The person can start a session from Nexus.";

impl Workbench {
    /// Refuses (`project_untrusted`) a caller whose project is gone or not trusted, or whose worktree is a pull
    /// request review. Each refusal says which of these it is. A trust answer that does not read counts as none.
    pub(crate) fn caller_trusted(&self, caller: &ThreadRecord) -> Result<(), OrchError> {
        let Some(project) = self.store().project(&caller.summary.project_id)? else {
            return refuse(OrchCode::ProjectUntrusted, GONE);
        };
        if self.worktree_of(caller).is_some_and(|w| w.review.is_some()) {
            return refuse(OrchCode::ProjectUntrusted, REVIEW);
        }
        match self.store().claude_trust(&project.id).unwrap_or(None) {
            Some(true) => Ok(()),
            Some(false) => refuse(OrchCode::ProjectUntrusted, NOT_TRUSTED),
            None => refuse(OrchCode::ProjectUntrusted, NOT_ANSWERED),
        }
    }
}
