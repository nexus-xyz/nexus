//! The `projectSettings` operations and `listFolders`, for `calls.rs` and `commands.rs`: `nexus_workbench::workspace`
//! does the work.

use nexus_protocol::args::Empty;
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::folders::ListFoldersArgs;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::project_settings::{GetProjectSettingsArgs, ProjectSettings, RemoveProjectArgs};
use nexus_workbench::project_links::CloudChange;

use super::calls::{Answer, Client, args, ok};
use super::shared_memory;
use super::workspace::{most, refused};

pub(super) const COMMANDS: &[&str] = &[ops::UpdateProject::INFO.name, ops::RemoveProject::INFO.name];

impl Client {
    /// The settings as this client gets them: the project's link, and what the agents share only where it can see that.
    async fn shown(&self, settings: ProjectSettings) -> Answer<ProjectSettings> {
        let project = self.linked(settings.project).await?;
        let signed = self.server.local.as_ref().and_then(|host| host.signed());
        let missing_secrets = match (&project.cloud, signed) {
            (Some(cloud), Some(signed)) => crate::cloud_projects::secret_names(signed, cloud).await,
            _ => None,
        };
        let shared_memory = settings.shared_memory;
        Ok(ProjectSettings {
            project,
            missing_secrets,
            shared_memory: shared_memory.filter(|_| shared_memory::offered(&self.server, self.peer)),
            ..settings
        })
    }

    pub(super) async fn folders(&self, call: Call) -> Answer {
        let ListFoldersArgs { path } = args::<ops::ListFolders>(call.args)?;
        let listed = self.server.api.list_folders(path).await;
        ok::<ops::ListFolders>(&listed.map_err(refused)?)
    }

    /// `searchProjectFiles`: only the owner's app connects to this host's projects.
    pub(super) async fn project_files(&self, call: Call) -> Answer {
        let args = args::<ops::SearchProjectFiles>(call.args)?;
        let found = self
            .workbench()
            .search_project_files(args, most(self.limits.search_matches));
        ok::<ops::SearchProjectFiles>(&found.await.map_err(refused)?)
    }

    pub(super) async fn project_settings(&self, call: Call) -> Answer {
        let GetProjectSettingsArgs { project } = args::<ops::GetProjectSettings>(call.args)?;
        let settings = self.workbench().project_settings(project).await;
        ok::<ops::GetProjectSettings>(&self.shown(settings.map_err(refused)?).await?)
    }

    async fn cloud_change(&self, cloud: &str) -> Answer<CloudChange> {
        let host = self.server.local.as_ref().filter(|host| host.links_projects());
        let host = host.ok_or_else(|| {
            let message = "This Nexus host links no folder to an organization's project.";
            ErrorObject::new("invalid_request", message).with_param("cloud")
        })?;
        let signed = host
            .signed()
            .ok_or_else(|| ErrorObject::new("engine_signed_out", "Sign in to Nexus first."))?;
        crate::cloud_projects::change(signed, cloud).await
    }

    pub(super) async fn change_project(&self, call: Call) -> Answer {
        if call.call == ops::UpdateProject::INFO.name {
            let args = args::<ops::UpdateProject>(call.args)?;
            if args.shared_memory.is_some() && !shared_memory::offered(&self.server, self.peer) {
                let error = ErrorObject::new("invalid_request", "This Nexus host has no shared memory here.");
                return Err(error.with_param("sharedMemory"));
            }
            let cloud = match &args.cloud {
                Some(cloud) => Some(self.cloud_change(cloud).await?),
                None => None,
            };
            let settings = self.workbench().change_project(args, cloud).await;
            return ok::<ops::UpdateProject>(&self.shown(settings.map_err(refused)?).await?);
        }
        let RemoveProjectArgs { project, .. } = args::<ops::RemoveProject>(call.args)?;
        self.workbench().take_project_off(project).await.map_err(refused)?;
        ok::<ops::RemoveProject>(&Empty {})
    }
}
