//! The core protocol's `projectSettings` operations. The handlers of the older `wb_project_*` calls do the work.

use nexus_agent_memory::Sharing;
use nexus_protocol::project_files::{SearchProjectFilesAnswer, SearchProjectFilesArgs};
use nexus_protocol::project_settings::{ProjectSettings, UpdateProjectArgs};
use nexus_protocol::shared_memory::ProjectMemory;

use super::{Found, Problem};
use crate::Workbench;
use crate::project_links::CloudChange;
use crate::session_feed::Moved;

fn failed(reason: String) -> Problem {
    Problem::failed(reason)
}

fn sharing(memory: &ProjectMemory) -> Found<Sharing> {
    Sharing::parse(memory.as_str()).ok_or_else(|| Problem::argument("sharedMemory", "There is no such choice."))
}

impl Workbench {
    fn settings_of(&self, id: &str) -> Found<ProjectSettings> {
        let project = self.store().project(id).map_err(failed)?;
        let project = project.ok_or_else(|| Problem::argument("project", "This computer has no such project."))?;
        Ok(ProjectSettings {
            setup: self.project_setup(id).map_err(failed)?,
            pinned: project.pinned,
            archived: project.archived,
            shared_memory: Some(self.memory_sharing(id).map_err(failed)?.as_str().into()),
            project: crate::project_rows::project_row(project),
            missing_secrets: None,
        })
    }

    /// `getProjectSettings`.
    pub async fn project_settings(&self, project: String) -> Found<ProjectSettings> {
        self.off_thread(move |workbench| workbench.settings_of(&project)).await
    }

    /// `updateProject`. The host reads `args.cloud` and gives the change it makes: only it knows who is signed in.
    pub async fn change_project(&self, args: UpdateProjectArgs, cloud: Option<CloudChange>) -> Found<ProjectSettings> {
        self.off_thread(move |workbench| {
            let id = &args.project;
            // All that can be refused comes before the first change.
            let before = workbench.settings_of(id)?;
            if args.name.as_ref().is_some_and(|name| name.trim().is_empty()) {
                return Err(Problem::argument("name", "A project needs a name."));
            }
            let sharing = args.shared_memory.as_ref().map(sharing).transpose()?;
            if let Some(name) = args.name.filter(|name| name.trim() != before.project.name) {
                workbench.rename_project(id, &name).map_err(failed)?;
            }
            if args.pinned.is_some() || args.archived.is_some() {
                let changed = workbench.update_project(id, args.pinned, args.archived);
                changed.map_err(failed)?;
            }
            if let Some(setup) = &args.setup {
                workbench.set_project_setup(id, Some(setup)).map_err(failed)?;
            }
            if let Some(change) = &cloud {
                let repository = before.project.repositories.first();
                let repository = repository.map(|name| name.to_lowercase()).unwrap_or_default();
                let changed = workbench.store().change_cloud(id, &repository, change);
                changed.map_err(failed)?;
                workbench.inner.host.moved(Moved::Projects);
            }
            if let Some(sharing) = sharing {
                workbench.set_memory_sharing(id, sharing).map_err(failed)?;
            }
            workbench.settings_of(id)
        })
        .await
    }

    /// `removeProject`.
    pub async fn take_project_off(&self, project: String) -> Found<()> {
        self.off_thread(move |workbench| {
            workbench.settings_of(&project)?;
            workbench.remove_project(&project).map_err(failed)
        })
        .await
    }

    /// `searchProjectFiles` ([`super::project_files`]). `most`: the most matches in a page.
    pub async fn search_project_files(
        &self,
        args: SearchProjectFilesArgs,
        most: u32,
    ) -> Found<SearchProjectFilesAnswer> {
        self.off_thread(move |workbench| super::project_files::search_project(workbench, &args, most))
            .await
    }
}
