//! Which sessions may start or schedule other sessions. A session under a limited launch (`claude_trust`) may be
//! reading text the person never vouched for: a project nobody trusted, a pull request's branch, a worktree whose
//! settings differ from its project's. Such a session can't start subsessions (`start_session`) or add schedules
//! (`schedule_session`), so text in it can't reach a trusted project or run again later on its own.

use std::path::Path;

use super::{OrchCode, OrchError, refuse};
use crate::Workbench;
use crate::claude_trust::{Place, launch_limited};
use crate::store::ThreadRecord;

/// Why a session under a limited launch can't start or schedule sessions.
pub(crate) const LIMITED: &str = "This session runs with the project's own settings off: the project is not trusted \
                                  in Nexus, or the session is in a pull request review or in a worktree whose \
                                  settings differ from the project's. So it can't start or schedule other sessions. \
                                  The person can start one from Nexus, or trust the project: right-click it in the \
                                  Nexus sidebar and choose Trust project.";

impl Workbench {
    /// Refuses (`project_untrusted`) when `caller` runs under a limited launch. A project that is gone, or a trust
    /// answer that does not read, counts as limited.
    pub(crate) fn caller_trusted(&self, caller: &ThreadRecord) -> Result<(), OrchError> {
        let Some(project) = self.store().project(&caller.summary.project_id)? else {
            return refuse(OrchCode::ProjectUntrusted, LIMITED);
        };
        let worktree = self.worktree_of(caller);
        let folder = worktree.as_ref().map_or(project.path.as_str(), |w| w.path.as_str());
        let place = Place {
            trusted: self.store().claude_trust(&project.id).unwrap_or(None),
            root: Path::new(&project.path),
            folder: Path::new(folder),
            review: worktree.as_ref().is_some_and(|w| w.review.is_some()),
        };
        if launch_limited(caller.summary.agent, place) {
            return refuse(OrchCode::ProjectUntrusted, LIMITED);
        }
        Ok(())
    }
}
