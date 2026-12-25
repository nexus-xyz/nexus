//! The `workspaceExtras` operations, for `calls.rs` and `commands.rs`: `nexus_workbench::workspace` does the work.

use nexus_protocol::args::SessionArgs;
use nexus_protocol::envelope::Call;
use nexus_protocol::ops::{self, Operation};
use nexus_workbench::session_feed::Moved;

use super::calls::{Answer, Client, args, ok};
use super::workspace::refused;

pub(super) const READS: &[&str] = &[
    ops::GetSessionPullRequests::INFO.name,
    ops::GetProjectCommands::INFO.name,
];

pub(super) const COMMANDS: &[&str] = &[
    ops::WriteSessionUpload::INFO.name,
    ops::ChangeSessionPullRequests::INFO.name,
    ops::SetProjectCommands::INFO.name,
];

impl Client {
    pub(super) async fn held_if_named(&self, session: Option<&String>) -> Answer<()> {
        match session {
            Some(session) => self.held(session).await,
            None => Ok(()),
        }
    }

    pub(super) async fn read_extras(&self, call: Call) -> Answer {
        if call.call == ops::GetProjectCommands::INFO.name {
            let args = args::<ops::GetProjectCommands>(call.args)?;
            self.held_if_named(args.session.as_ref()).await?;
            let commands = self.workbench().project_commands(args).await;
            return ok::<ops::GetProjectCommands>(&commands.map_err(refused)?);
        }
        let SessionArgs { session } = args::<ops::GetSessionPullRequests>(call.args)?;
        self.held(&session).await?;
        let pulls = self.workbench().session_pull_requests(session).await;
        ok::<ops::GetSessionPullRequests>(&pulls.map_err(refused)?)
    }

    pub(super) async fn change_extras(&self, call: Call) -> Answer {
        match call.call.as_str() {
            name if name == ops::WriteSessionUpload::INFO.name => {
                let args = args::<ops::WriteSessionUpload>(call.args)?;
                self.held(&args.session).await?;
                let session = args.session.clone();
                let written = self.server.api.write_session_upload(args).await;
                // As after `writeSessionFile`.
                self.server.hub.moved(Moved::Session(session));
                ok::<ops::WriteSessionUpload>(&written.map_err(refused)?)
            }
            name if name == ops::ChangeSessionPullRequests::INFO.name => {
                let args = args::<ops::ChangeSessionPullRequests>(call.args)?;
                self.held(&args.session).await?;
                let workbench = self.workbench();
                let pulls = workbench.change_session_pull_requests(args.session, args.change).await;
                ok::<ops::ChangeSessionPullRequests>(&pulls.map_err(refused)?)
            }
            _ => {
                let args = args::<ops::SetProjectCommands>(call.args)?;
                self.held_if_named(args.session.as_ref()).await?;
                let commands = self.workbench().set_project_commands(args).await;
                ok::<ops::SetProjectCommands>(&commands.map_err(refused)?)
            }
        }
    }
}
