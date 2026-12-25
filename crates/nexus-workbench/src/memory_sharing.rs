//! Whether a project's agents share notes with the person's other projects (`nexus_agent_memory::Sharing`).
//!
//! Every project shares by default, including projects from before this setting: an agent's `remember` saves for all
//! projects, and its sessions read every project's shared notes. The person can set a project to "This repository
//! only" from its sidebar menu or Settings › Shared memory. The choice is kept per project in the store
//! (`project_memory_sharing`) and is separate from trusting the project's own settings (`claude_trust`).
//!
//! A review worktree never shares: its branch is someone else's, so its agents save to its repository only. A store
//! that does not read keeps the launch to its repository too.
//!
//! The launch passes the mode to the memory tools through `nexus_agent_memory::tools::SHARING_ENV`, and renders the
//! startup notes in the same mode. Notes never move when the setting changes.

use nexus_agent_memory::Sharing;

use crate::event::Project;
use crate::{Result, Workbench};

/// The mode a launch uses: the project's choice, or this repository only for a review.
pub fn launch_sharing(chosen: Sharing, review: bool) -> Sharing {
    if review && chosen != Sharing::Off {
        Sharing::Repository
    } else {
        chosen
    }
}

impl Workbench {
    /// The notes that agents share here. None: this host keeps none.
    pub fn shared_memory(&self) -> Option<nexus_agent_memory::Store> {
        self.config().memory
    }

    /// The project's Memory choice.
    pub fn memory_sharing(&self, project_id: &str) -> Result<Sharing> {
        let store = self.store();
        if store.project(project_id)?.is_none() {
            return Err("That project is no longer open.".into());
        }
        store.memory_sharing(project_id)
    }

    /// Keeps the person's choice and answers with it.
    pub fn set_memory_sharing(&self, project_id: &str, sharing: Sharing) -> Result<Sharing> {
        let store = self.store();
        if store.project(project_id)?.is_none() {
            return Err("That project is no longer open.".into());
        }
        store.set_memory_sharing(project_id, sharing)?;
        store.memory_sharing(project_id)
    }

    /// The mode for a session of `project` ([`launch_sharing`]).
    pub(crate) fn memory_sharing_launch(&self, project: &Project, review: bool) -> Sharing {
        let chosen = self.store().memory_sharing(&project.id).unwrap_or_else(|error| {
            eprintln!("nexus-workbench: could not read the project's Memory choice: {error}");
            Sharing::Repository
        });
        launch_sharing(chosen, review)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_review_never_shares() {
        assert_eq!(launch_sharing(Sharing::Off, true), Sharing::Off);
        assert_eq!(launch_sharing(Sharing::Off, false), Sharing::Off);
        assert_eq!(launch_sharing(Sharing::Shared, true), Sharing::Repository);
        assert_eq!(launch_sharing(Sharing::Shared, false), Sharing::Shared);
        assert_eq!(launch_sharing(Sharing::Repository, false), Sharing::Repository);
    }

    #[test]
    fn the_store_keeps_the_choice_per_project_and_shares_by_default() {
        let dir = std::env::temp_dir().join(format!("nexus-memory-sharing-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let path = dir.join("workbench.sqlite3");
        let store = crate::store::Store::open(&path).expect("a store");
        let project = store.add_project(&dir, 1).expect("a project");
        assert_eq!(store.memory_sharing(&project.id), Ok(Sharing::Shared));
        store
            .set_memory_sharing(&project.id, Sharing::Repository)
            .expect("saved");
        assert_eq!(store.memory_sharing(&project.id), Ok(Sharing::Repository));
        let db = rusqlite::Connection::open(path).expect("open fixture database");
        db.execute(
            "update project_memory_sharing set sharing = 'foo' where project_id = ?1",
            [&project.id],
        )
        .expect("save unknown value");
        assert_eq!(store.memory_sharing(&project.id), Ok(Sharing::Repository));
        store.remove_project(&project.id).expect("removed");
        assert_eq!(store.memory_sharing(&project.id), Ok(Sharing::Shared));
        std::fs::remove_dir_all(dir).ok();
    }
}
