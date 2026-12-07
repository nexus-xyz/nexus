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
                    Open the project again in Nexus.";

const NOT_ANSWERED: &str = "This project needs a trust decision. \
                            This session can't start or schedule other sessions. \
                            To trust the project, right-click the project in the Nexus sidebar and choose Trust project.";

const NOT_TRUSTED: &str = "You chose Don't trust for this project. \
                           This session can't start or schedule other sessions. \
                           Start a session from Nexus. \
                           To trust the project, right-click the project in the Nexus sidebar and choose Trust project.";

const TRUST_UNREADABLE: &str = "Nexus could not read this project's trust answer. \
                               This session can't start or schedule other sessions. Try again.";

const REVIEW: &str = "This session reviews someone else's pull request. \
                      This session can't start or schedule other sessions. Start a session from Nexus.";

impl Workbench {
    /// Checks whether the caller may start or schedule sessions based on project trust and review status.
    pub(crate) fn caller_trusted(&self, caller: &ThreadRecord) -> Result<(), OrchError> {
        let Some(project) = self.store().project(&caller.summary.project_id)? else {
            return refuse(OrchCode::ProjectNotOpen, GONE);
        };
        if self.worktree_of(caller).is_some_and(|w| w.review.is_some()) {
            return refuse(OrchCode::ProjectUntrusted, REVIEW);
        }
        match self.store().claude_trust(&project.id) {
            Ok(Some(true)) => Ok(()),
            Ok(Some(false)) => refuse(OrchCode::ProjectUntrusted, NOT_TRUSTED),
            Ok(None) => refuse(OrchCode::ProjectUntrusted, NOT_ANSWERED),
            Err(error) => {
                eprintln!("nexus-workbench: could not read the project's Claude trust: {error}");
                refuse(OrchCode::ProjectUntrusted, TRUST_UNREADABLE)
            }
        }
    }
}
