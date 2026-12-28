//! What a server with the `workspaceExtras` feature does besides: a save over `limits.fileBytes`, the session's pull
//! requests, and its project's commands.

use nexus_protocol::args::{SessionArgs, UploadAttachmentArgs};
use nexus_protocol::extras::{
    ChangeSessionPullRequestsArgs, GetProjectCommandsArgs, ProjectCommand, ProjectCommands, PullRequestsChange,
    SetProjectCommandsArgs, WriteSessionUploadArgs,
};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{
    ChangeSessionPullRequests, GetProjectCommands, GetSessionPullRequests, SetProjectCommands, UploadAttachment,
    WriteSessionUpload,
};
use nexus_protocol::wire::Time;
use nexus_protocol::workspace::BaseHash;
use nexus_protocol_client::Client;
use nexus_remote::CallError as Failed;
use nexus_workbench::attachment_upload::{Outgoing, UploadRun, send_ahead};
use nexus_workbench::pushed_branches::{Pushed, PushedBranch};
use nexus_workbench::scripts::ProjectScript;
use serde_json::Value;

use super::{CoreWorkspace, Got, Miss, json, text};

/// The calls about the commands of a session's project. They name the project, not the session.
pub(crate) const PROJECT_COMMANDS: [&str; 2] = ["wb_project_scripts", "wb_project_scripts_set"];

/// Saves the commands of project `project` of this computer, whose engine `client` reaches. None: it did not do it, so
/// the older way can.
pub(crate) async fn save_project_commands(
    client: Client,
    project: String,
    scripts: Vec<ProjectScript>,
) -> Option<Result<Vec<ProjectScript>, Failed>> {
    let args = SetProjectCommandsArgs {
        project: Some(project),
        session: None,
        commands: scripts.into_iter().map(command).collect(),
        idempotency_key: Client::new_key(),
    };
    // The project says whose commands these are, so there is no session.
    let core = CoreWorkspace::new(client, String::new())?;
    match core.save_commands(args).await {
        Ok(saved) => Some(Ok(saved)),
        Err(miss) => miss.failed().map(Err),
    }
}

fn command(script: ProjectScript) -> ProjectCommand {
    ProjectCommand {
        id: script.id,
        name: script.name,
        command: script.command,
        shortcut: script.shortcut,
    }
}

fn scripts(saved: ProjectCommands) -> Vec<ProjectScript> {
    let script = |command: ProjectCommand| ProjectScript {
        id: command.id,
        name: command.name,
        command: command.command,
        shortcut: command.shortcut,
    };
    saved.commands.into_iter().map(script).collect()
}

/// None for a time that is not one, which no server sends.
fn millis(time: &Time) -> Option<i64> {
    let time = chrono::DateTime::parse_from_rfc3339(&time.0).ok()?;
    Some(time.timestamp_millis())
}

fn list<T: serde::de::DeserializeOwned>(args: &Value, name: &str) -> Got<T> {
    serde_json::from_value(args[name].clone()).map_err(|_| Miss::Elsewhere)
}

impl CoreWorkspace {
    /// Goes on when the server has these operations.
    pub(super) fn extras(&self) -> Got<()> {
        let hello = self.client.hello().ok_or(Miss::Elsewhere)?;
        let has = hello.features.contains(&Feature::WorkspaceExtras);
        has.then_some(()).ok_or(Miss::Elsewhere)
    }

    /// Writes `content` over the file `path`, which holds `base`.
    pub(super) async fn write_large(&self, path: String, content: &str, base: String) -> Got<()> {
        let attachment = self.upload(&path, content.as_bytes()).await?;
        let args = WriteSessionUploadArgs {
            session: self.session.clone(),
            path,
            attachment,
            base_sha256: BaseHash(Some(base)),
            idempotency_key: Client::new_key(),
        };
        self.change::<WriteSessionUpload>(&args).await.map(drop)
    }

    /// The id that the server gives `bytes`. The file has not changed yet, so after any failure another way can save.
    async fn upload(&self, name: &str, bytes: &[u8]) -> Got<String> {
        let file = Outgoing { id: 0, name, bytes };
        let send = |piece: nexus_workbench::attachment_upload::Piece| async move {
            let args = UploadAttachmentArgs {
                session: Some(self.session.clone()),
                idempotency_key: format!("{}-{}", piece.upload, piece.offset),
                upload: piece.upload,
                name: name.rsplit('/').next().unwrap_or(name).to_owned(),
                media_type: "application/octet-stream".into(),
                data: piece.data,
                done: piece.done,
            };
            self.change::<UploadAttachment>(&args)
                .await
                .map(|answer| answer.attachment)
        };
        let sent = send_ahead(&[file], &UploadRun::default(), send).await;
        sent.ok().and_then(|mut ids| ids.pop()).ok_or(Miss::Elsewhere)
    }

    /// `wb_pushed_branches`: the branches the session's agent pushed.
    pub(super) async fn pushed_branches(&self) -> Got<Value> {
        self.extras()?;
        let args = SessionArgs {
            session: self.session.clone(),
        };
        let has = self.read::<GetSessionPullRequests>(&args).await?;
        let pushed = has.pushed_branches.into_iter().filter_map(|pushed| {
            Some(Pushed {
                at: millis(&pushed.at)?,
                branch: PushedBranch {
                    host: pushed.host,
                    repository: pushed.repository,
                    branch: pushed.branch,
                },
            })
        });
        json(pushed.collect::<Vec<_>>())
    }

    /// `wb_link_pull_request`, `wb_attach_pull_requests`, `wb_detach_pull_requests` and `wb_settle_merged`. Their
    /// callers read nothing of the answer: the session's own news tells what changed.
    pub(super) async fn change_pull_requests(&self, call: &str, args: &Value) -> Got<Value> {
        self.extras()?;
        let change = match call {
            "wb_link_pull_request" => PullRequestsChange::Found {
                url: text(args, "url")?.to_owned(),
            },
            "wb_attach_pull_requests" => PullRequestsChange::Attach {
                urls: list(args, "urls")?,
            },
            "wb_detach_pull_requests" => PullRequestsChange::Detach {
                urls: list(args, "urls")?,
            },
            _ => PullRequestsChange::Merged {
                number: list(args, "number")?,
                archive: args["archive"].as_bool().unwrap_or_default(),
            },
        };
        let args = ChangeSessionPullRequestsArgs {
            session: self.session.clone(),
            change,
            idempotency_key: Client::new_key(),
        };
        self.change::<ChangeSessionPullRequests>(&args).await?;
        Ok(Value::Null)
    }

    /// `wb_project_scripts`: the commands of the session's project.
    pub(super) async fn project_commands(&self) -> Got<Value> {
        self.extras()?;
        let args = GetProjectCommandsArgs {
            project: None,
            session: Some(self.session.clone()),
        };
        json(scripts(self.read::<GetProjectCommands>(&args).await?))
    }

    /// `wb_project_scripts_set`: saves them, and answers what was saved.
    pub(super) async fn set_project_commands(&self, args: &Value) -> Got<Value> {
        let commands: Vec<ProjectScript> = list(args, "scripts")?;
        let args = SetProjectCommandsArgs {
            project: None,
            session: Some(self.session.clone()),
            commands: commands.into_iter().map(command).collect(),
            idempotency_key: Client::new_key(),
        };
        json(self.save_commands(args).await?)
    }

    async fn save_commands(&self, args: SetProjectCommandsArgs) -> Got<Vec<ProjectScript>> {
        self.extras()?;
        self.change::<SetProjectCommands>(&args).await.map(scripts)
    }
}
