//! Which sessions and projects an agent may act on: any the person owns in the organization Nexus is signed in to,
//! in any project. Not only the caller's own subsessions.
//!
//! A session synced to an account is the person's when that account is the one session sync is signed in to. Any other
//! session lives only in this computer's store, under the signed-in organization's scope, so it is the person's too.
//! That holds for a synced one as well while sync is off and answers for no account, unless Gateway named the signed-in
//! person and the session was synced for another. Side chats belong to the session they sit beside, and are left out.
//! Projects are this computer's list, so every one is the person's.

use super::Targets;
use crate::Workbench;
use crate::event::Project;
use crate::linked::{OrchCode, OrchError};
use crate::session_owner::Maker;
use crate::store::ThreadRecord;

/// The person's sessions and projects, as [`Targets`].
pub struct Owned<'a> {
    workbench: &'a Workbench,
    undo: Option<super::UndoGrant>,
}

const NOT_OWNED: &str = "That session is not one of the person's in the organization Nexus is signed in to.";

impl<'a> Owned<'a> {
    pub fn new(workbench: &'a Workbench) -> Owned<'a> {
        Owned { workbench, undo: None }
    }

    /// The same targets, for the steps of an undo the executor kept ([`Targets::undo_grant`]).
    pub(super) fn for_undo(workbench: &'a Workbench, grant: super::UndoGrant) -> Owned<'a> {
        Owned {
            workbench,
            undo: Some(grant),
        }
    }

    /// Check all targets before a changing action or undo can apply any of its steps.
    pub(crate) fn check_sandbox(
        &self,
        caller: &ThreadRecord,
        action: &str,
        args: &serde_json::Value,
    ) -> Result<(), OrchError> {
        use super::store::{ids, text};
        use crate::agent_sandbox::Policy;
        if self.workbench.sandbox_policy(&caller.summary.id, caller.summary.agent) != Policy::Desktop {
            return Ok(());
        }
        let args = || super::args_object(args);
        let check = |target: ThreadRecord| self.workbench.allow_nexus(caller, target.summary.agent);
        match action {
            "session.archive" | "session.restore" | "session.pin" | "session.snooze" | "session.stop" => {
                for id in ids(&args()?, "session_ids")? {
                    check(self.session(&id)?)?;
                }
            }
            "session.rename" | "session.open" | "session.delete" => {
                let args = args()?;
                let id = text(&args, "session_id")?
                    .ok_or_else(|| OrchError::new(OrchCode::BadInput, "session_id is required."))?;
                check(self.session(id)?)?;
            }
            "project.archive" | "project.restore" => {
                let projects = ids(&args()?, "project_ids")?;
                let records = self.workbench.store().threads(&caller.scope)?;
                for target in records {
                    if projects.contains(&target.summary.project_id) {
                        check(target)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn owns(&self, record: &ThreadRecord) -> Result<bool, OrchError> {
        if !self.workbench.in_scope(&record.scope) || record.summary.side_chat {
            return Ok(false);
        }
        if self.workbench.inner.host.signs_in_a_person() && *record.scope.maker() != Maker::Anyone {
            return Ok(true);
        }
        let id = &record.summary.id;
        if let Some(mine) = self.workbench.synced_for_me(id)? {
            return Ok(mine);
        }
        let Some(owner) = self.workbench.reader().synced_owner(id, &record.scope)? else {
            return Ok(true);
        };
        let active = match self.workbench.inner.host.session_choice_identity() {
            Some(identity) => self.workbench.reader().sign_in_person(&identity)?.flatten(),
            None => None,
        };
        Ok(active.is_none_or(|person| person == owner))
    }
}

impl Targets for Owned<'_> {
    fn session(&self, id: &str) -> Result<ThreadRecord, OrchError> {
        // Another person's session is answered as one that never was.
        let shown =
            |record: &ThreadRecord| !self.workbench.in_org(&record.scope) || self.workbench.in_scope(&record.scope);
        let Some(record) = self.workbench.reader().thread(id)?.filter(shown) else {
            return Err(OrchError::new(
                OrchCode::BadInput,
                format!("No session has the id {id}."),
            ));
        };
        if !self.owns(&record)? {
            return Err(OrchError::new(OrchCode::NotOwned, NOT_OWNED));
        }
        Ok(record)
    }

    fn sessions(&self) -> Result<Vec<ThreadRecord>, OrchError> {
        let scope = self.workbench.config().scope;
        // Read first, then let the store go: `owns` takes it again for each session.
        let records = self.workbench.store().threads(&scope)?;
        let mut owned = Vec::new();
        for record in records {
            if self.owns(&record)? {
                owned.push(record);
            }
        }
        Ok(owned)
    }

    fn project(&self, id: &str) -> Result<Project, OrchError> {
        self.workbench
            .store()
            .project(id)?
            .ok_or_else(|| OrchError::new(OrchCode::BadInput, format!("No project has the id {id}.")))
    }

    fn projects(&self) -> Result<Vec<Project>, OrchError> {
        Ok(self.workbench.projects()?)
    }

    fn undo_grant(&self) -> Option<&super::UndoGrant> {
        self.undo.as_ref()
    }
}

#[cfg(test)]
#[path = "owned_tests.rs"]
mod tests;
