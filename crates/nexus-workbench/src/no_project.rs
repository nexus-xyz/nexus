//! Sessions with no project. Their files are in a folder of the machine's home that the engine makes when the first
//! one starts. In the store that folder is a project, as every session has one. Apps see neither: such a session's row
//! has no project, and no list of projects has the folder.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use crate::api::{Api, Machine, blocking};
use crate::event::Project;
use crate::{Result, Workbench, git};

/// The names the folder can have in the home folder. The first is the one of `wb_project_default`. A person can have a
/// repository of that name there, which is a project like any other: then it is the next.
const FOLDERS: [&str; 2] = ["nexus", "nexus-sessions"];

/// The home folder of the machine that the sessions run on.
#[derive(Default)]
pub(crate) struct Home {
    machine: OnceLock<Arc<dyn Machine>>,
    path: OnceLock<Option<PathBuf>>,
}

impl Home {
    fn path(&self) -> Option<&Path> {
        let machine = self.machine.get()?;
        self.path.get_or_init(|| machine.home().ok()).as_deref()
    }
}

/// Whether `folder` is in a repository that came from somewhere. What an agent made there itself has no remote.
fn has_a_remote(folder: &Path) -> bool {
    git::project_top(folder).is_some_and(|top| !git::remotes(&top).is_empty())
}

impl Workbench {
    /// The machine whose home folder has the folder of the sessions with no project.
    pub(crate) fn runs_on(&self, machine: Arc<dyn Machine>) {
        // A second Api of the same workbench is on the same machine.
        let _ = self.inner.home.machine.set(machine);
    }

    fn no_project_folders(&self) -> impl Iterator<Item = PathBuf> {
        let home = self.inner.home.path().map(Path::to_path_buf);
        let folders = home.into_iter().flat_map(|home| FOLDERS.map(|name| home.join(name)));
        folders.filter(|folder| !has_a_remote(folder))
    }

    /// The project on `folder`, an empty folder of the person's own. It is made when it is missing.
    pub(crate) fn own_folder(&self, folder: &Path) -> Result<Project> {
        std::fs::create_dir_all(folder).map_err(|e| format!("Could not create {}: {e}", folder.display()))?;
        let project = self.add_project(folder)?;
        // Nothing in it came from someone else.
        self.trust_own_project(&project.id)?;
        Ok(project)
    }

    /// The ids of the store's projects that mean no project.
    pub(crate) fn no_project_ids(&self) -> Result<Vec<String>> {
        let folders = self.no_project_folders();
        let ids = folders.map(|folder| self.reader().project_at(&folder));
        ids.filter_map(Result::transpose).collect()
    }
}

impl Api {
    /// The store's project of a session with no project. Its folder is made when it is missing.
    pub(crate) async fn no_project(&self) -> Result<Project> {
        let workbench = self.workbench().clone();
        blocking(move || {
            let folder = workbench.no_project_folders().next();
            workbench.own_folder(&folder.ok_or("There is no folder for a session with no project.")?)
        })
        .await
    }
}
