//! The `agentWork` operations, for `calls.rs` and `commands.rs`: the workbench does the work.

use nexus_protocol::agent_work::{
    ChangeSessionWorktreeArgs, ChangeTaskAnswer, ChangeTaskArgs, CompactSessionArgs, GetSessionConnectionAnswer,
    ReadTaskOutputAnswer, ReadTaskOutputArgs, RestoreSessionFilesAnswer, RestoreSessionFilesArgs, TaskChange,
    WorktreeChange,
};
use nexus_protocol::args::{Empty, SessionArgs, SessionCommandArgs};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::wire::Bytes;
use nexus_workbench::WentBack;
use nexus_workbench::session_feed::Moved;

use super::calls::{Answer, Client, args, ok};

pub(super) const READS: &[&str] = &[ops::ReadTaskOutput::INFO.name, ops::GetSessionConnection::INFO.name];

pub(super) const COMMANDS: &[&str] = &[
    ops::ChangeTask::INFO.name,
    ops::CompactSession::INFO.name,
    ops::StopSessionSetup::INFO.name,
    ops::RestoreSessionFiles::INFO.name,
    ops::ChangeSessionWorktree::INFO.name,
];

/// These end or free what a session does, so they wait for none of its other commands.
pub(super) const AT_ONCE: &[&str] = &[ops::ChangeTask::INFO.name, ops::StopSessionSetup::INFO.name];

/// These wait for the agent's process or for git.
pub(super) const SLOW: &[&str] = &[
    ops::ChangeTask::INFO.name,
    ops::CompactSession::INFO.name,
    ops::RestoreSessionFiles::INFO.name,
    ops::ChangeSessionWorktree::INFO.name,
];

/// The most paths that an answer names of the files that stay.
const MOST_STAYED: usize = 200;

fn refused(reason: String) -> ErrorObject {
    ErrorObject::new("invalid_request", reason)
}

impl Client {
    pub(super) async fn read_agent_work(&self, call: Call) -> Answer {
        let api = &self.server.api;
        if call.call == ops::GetSessionConnection::INFO.name {
            let SessionArgs { session } = args::<ops::GetSessionConnection>(call.args)?;
            self.held(&session).await?;
            let connection = api.connection(&session).await.map_err(refused)?;
            return ok::<ops::GetSessionConnection>(&GetSessionConnectionAnswer {
                connection: Box::new(connection),
            });
        }
        let ReadTaskOutputArgs { session, task } = args::<ops::ReadTaskOutput>(call.args)?;
        self.held(&session).await?;
        let read = api.task_output(&session, &task).await.map_err(refused)?;
        ok::<ops::ReadTaskOutput>(&ReadTaskOutputAnswer {
            output: read.output,
            total_bytes: Bytes(read.total_bytes),
            truncated: read.truncated,
        })
    }

    pub(super) async fn change_agent_work(&self, call: Call) -> Answer {
        let api = &self.server.api;
        match call.call.as_str() {
            name if name == ops::ChangeTask::INFO.name => {
                let ChangeTaskArgs { session, change, .. } = args::<ops::ChangeTask>(call.args)?;
                self.held(&session).await?;
                let backgrounded = match change {
                    TaskChange::Stop { task } => {
                        api.task_stop(&session, &task).await.map_err(refused)?;
                        None
                    }
                    TaskChange::Background { tool_call } => {
                        Some(api.task_background(&session, &tool_call).await.map_err(refused)?)
                    }
                };
                ok::<ops::ChangeTask>(&ChangeTaskAnswer { backgrounded })
            }
            name if name == ops::CompactSession::INFO.name => {
                let CompactSessionArgs {
                    session, instructions, ..
                } = args::<ops::CompactSession>(call.args)?;
                self.held(&session).await?;
                api.compact(&session, instructions).await.map_err(refused)?;
                ok::<ops::CompactSession>(&Empty {})
            }
            name if name == ops::StopSessionSetup::INFO.name => {
                let SessionCommandArgs { session, .. } = args::<ops::StopSessionSetup>(call.args)?;
                self.held(&session).await?;
                api.setup_stop(&session);
                ok::<ops::StopSessionSetup>(&Empty {})
            }
            name if name == ops::RestoreSessionFiles::INFO.name => {
                let RestoreSessionFilesArgs {
                    session,
                    after,
                    dry_run,
                    ..
                } = args::<ops::RestoreSessionFiles>(call.args)?;
                self.held(&session).await?;
                let turn = i64::try_from(after.0).unwrap_or(i64::MAX);
                let restored = if dry_run {
                    api.revert_preview(&session, turn).await
                } else {
                    let restored = api.revert_to_turn(&session, turn).await;
                    // As after `writeSessionFile`.
                    self.server.hub.moved(Moved::Session(session));
                    restored
                };
                let WentBack { files, mut stayed } = restored.map_err(refused)?;
                let stayed_count = u32::try_from(stayed.len()).unwrap_or(u32::MAX);
                stayed.truncate(MOST_STAYED);
                ok::<ops::RestoreSessionFiles>(&RestoreSessionFilesAnswer {
                    files,
                    stayed,
                    stayed_count,
                })
            }
            _ => {
                let ChangeSessionWorktreeArgs { session, change, .. } = args::<ops::ChangeSessionWorktree>(call.args)?;
                self.held(&session).await?;
                match change {
                    WorktreeChange::Move => api.move_to_worktree(&session).await,
                    WorktreeChange::Remove => api.worktree_remove(&session).await,
                    WorktreeChange::Other(change) => Err(format!("This Nexus host does not know {change}.")),
                }
                .map_err(|reason| refused(reason).with_param("change"))?;
                self.server.hub.moved(Moved::Session(session.clone()));
                ok::<ops::ChangeSessionWorktree>(&self.row(session).await?)
            }
        }
    }
}
