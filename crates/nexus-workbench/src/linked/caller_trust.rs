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

const GONE: &str = "This session's project is no longer open in Nexus. \
                    This session can't start or schedule other sessions. \
                    Open the project again or start a session from Nexus.";

const NOT_ANSWERED: &str = "This project needs a trust decision. \
                            This session can't start or schedule other sessions. \
                            To trust the project, right-click it in the Nexus sidebar and choose Trust project.";

const NOT_TRUSTED: &str = "The person chose Don't trust for this project. \
                           This session can't start or schedule other sessions. \
                           Start a session from Nexus or choose Trust project in the project's sidebar menu.";

const REVIEW: &str = "This session reviews someone else's pull request. \
                      This session can't start or schedule other sessions. Start a session from Nexus.";

impl Workbench {
    /// Checks whether the caller may start or schedule sessions. An unreadable trust answer counts as unanswered.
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
