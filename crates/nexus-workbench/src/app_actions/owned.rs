//! Which sessions and projects an agent may act on: any the person owns in the organization Nexus is signed in to,
//! in any project. Not only the caller's own subsessions.
//!
//! A session lives in this computer's store, under the signed-in organization's scope, so it is the person's. An
//! account that an earlier build bound the session to for sync does not count: nothing answers for it now. Side chats
//! belong to the session they sit beside, and are left out. Projects are this computer's list, so every one is the
//! person's.

use super::Targets;
use crate::Workbench;
use crate::event::Project;
use crate::linked::{OrchCode, OrchError};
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

    fn owns(&self, record: &ThreadRecord) -> bool {
        self.workbench.in_scope(&record.scope) && !record.summary.side_chat
    }
}

impl Targets for Owned<'_> {
    fn session(&self, id: &str) -> Result<ThreadRecord, OrchError> {
        let Some(record) = self.workbench.reader().thread(id)? else {
            return Err(OrchError::new(
                OrchCode::BadInput,
                format!("No session has the id {id}."),
            ));
        };
        if !self.owns(&record) {
            return Err(OrchError::new(OrchCode::NotOwned, NOT_OWNED));
        }
        Ok(record)
    }

    fn sessions(&self) -> Result<Vec<ThreadRecord>, OrchError> {
        let scope = self.workbench.config().scope;
        let records = self.workbench.store().threads(&scope)?;
        Ok(records.into_iter().filter(|record| self.owns(record)).collect())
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
