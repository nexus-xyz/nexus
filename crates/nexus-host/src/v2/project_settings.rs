//! The `projectSettings` operations and `listFolders`, for `calls.rs` and `commands.rs`: `nexus_workbench::workspace`
//! does the work.

use nexus_protocol::args::Empty;
use nexus_protocol::envelope::Call;
use nexus_protocol::folders::ListFoldersArgs;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::project_settings::{GetProjectSettingsArgs, RemoveProjectArgs};

use super::calls::{Answer, Client, args, ok};
use super::workspace::refused;

pub(super) const COMMANDS: &[&str] = &[ops::UpdateProject::INFO.name, ops::RemoveProject::INFO.name];

impl Client {
    pub(super) async fn folders(&self, call: Call) -> Answer {
        let ListFoldersArgs { path } = args::<ops::ListFolders>(call.args)?;
        let listed = self.server.api.list_folders(path).await;
        ok::<ops::ListFolders>(&listed.map_err(refused)?)
    }

    pub(super) async fn project_settings(&self, call: Call) -> Answer {
        let GetProjectSettingsArgs { project } = args::<ops::GetProjectSettings>(call.args)?;
        let settings = self.workbench().project_settings(project).await;
        ok::<ops::GetProjectSettings>(&settings.map_err(refused)?)
    }

    pub(super) async fn change_project(&self, call: Call) -> Answer {
        if call.call == ops::UpdateProject::INFO.name {
            let args = args::<ops::UpdateProject>(call.args)?;
            let settings = self.workbench().change_project(args).await;
            return ok::<ops::UpdateProject>(&settings.map_err(refused)?);
        }
        let RemoveProjectArgs { project, .. } = args::<ops::RemoveProject>(call.args)?;
        self.workbench().take_project_off(project).await.map_err(refused)?;
        ok::<ops::RemoveProject>(&Empty {})
    }
}
