//! The core protocol's `projectSettings` operations. The handlers of the older `wb_project_*` calls do the work.

use nexus_protocol::project_settings::{ProjectSettings, UpdateProjectArgs};
use nexus_protocol::rows::Project;

use super::{Found, Problem};
use crate::Workbench;

fn failed(reason: String) -> Problem {
    Problem::failed(reason)
}

impl Workbench {
    fn settings_of(&self, id: &str) -> Found<ProjectSettings> {
        let project = self.store().project(id).map_err(failed)?;
        let project = project.ok_or_else(|| Problem::argument("project", "This computer has no such project."))?;
        Ok(ProjectSettings {
            setup: self.project_setup(id).map_err(failed)?,
            pinned: project.pinned,
            archived: project.archived,
            project: Project {
                id: project.id,
                name: project.name,
                org: None,
                ..Project::default()
            },
        })
    }

    /// `getProjectSettings`.
    pub async fn project_settings(&self, project: String) -> Found<ProjectSettings> {
        self.off_thread(move |workbench| workbench.settings_of(&project)).await
    }

    /// `updateProject`.
    pub async fn change_project(&self, args: UpdateProjectArgs) -> Found<ProjectSettings> {
        self.off_thread(move |workbench| {
            let id = &args.project;
            // All that can be refused comes before the first change.
            let before = workbench.settings_of(id)?;
            if args.name.as_ref().is_some_and(|name| name.trim().is_empty()) {
                return Err(Problem::argument("name", "A project needs a name."));
            }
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
}
