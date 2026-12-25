//! The core protocol's `projectSettings` operations, for which the handlers of the older `wb_project_*` calls do the
//! work, and its `projectTrust` operations ([`super::project_trust`]).

use nexus_agent_memory::Sharing;
use nexus_protocol::project_settings::{ProjectSettings, UpdateProjectArgs};
use nexus_protocol::project_trust::{AnswerProjectTrustArgs, GetProjectTrustArgs, ProjectTrust};
use nexus_protocol::shared_memory::ProjectMemory;

use super::{Found, Problem, project_trust};
use crate::Workbench;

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

    /// `getProjectTrust`, with the organization's projects as Gateway lists them now.
    pub async fn get_project_trust(&self, args: GetProjectTrustArgs) -> Found<ProjectTrust> {
        crate::claude_trust::organization::refresh_for(self, &args.project).await;
        self.off_thread(move |workbench| project_trust::get(workbench, &args))
            .await
    }

    /// `answerProjectTrust`. Only for an app on the person's own computer: the caller checks who asks.
    pub async fn answer_project_trust(&self, args: AnswerProjectTrustArgs) -> Found<ProjectTrust> {
        self.off_thread(move |workbench| project_trust::answer(workbench, &args))
            .await
    }
}
