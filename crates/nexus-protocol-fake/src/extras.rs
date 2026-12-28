//! The `workspaceExtras` operations: a large save, a session's pull requests, and its project's commands.

use nexus_protocol::args::{SessionArgs, UploadAttachmentArgs};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::extras::{
    ChangeSessionPullRequestsArgs, GetProjectCommandsArgs, ProjectCommand, PullRequestsChange, SetProjectCommandsArgs,
    WriteSessionUploadArgs,
};
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, Effect, parse};
use crate::workspace_calls::decode;

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

/// The commands as a server keeps them, or why it refuses them.
fn trimmed(commands: Vec<ProjectCommand>) -> Result<Vec<ProjectCommand>, ErrorObject> {
    let mut kept: Vec<ProjectCommand> = Vec::new();
    for command in commands {
        let trim = |text: String| text.trim().to_owned();
        let command = ProjectCommand {
            id: trim(command.id),
            name: trim(command.name),
            command: trim(command.command),
            shortcut: command.shortcut.map(trim).filter(|key| !key.is_empty()),
        };
        if command.id.is_empty() || command.name.is_empty() || command.command.is_empty() {
            return Err(refused("commands", "Each command has an id, a name and a command."));
        }
        let same = |other: &ProjectCommand| {
            other.id == command.id
                || other.name.to_lowercase() == command.name.to_lowercase()
                || (command.shortcut.is_some() && other.shortcut == command.shortcut)
        };
        if kept.iter().any(same) {
            return Err(refused("commands", "Two commands share an id, a name or a key."));
        }
        kept.push(command);
    }
    Ok(kept)
}

impl FakeServer {
    /// Keeps the bytes of a chunk, until its upload is done and named.
    pub(crate) fn keep_chunk(&mut self, args: &UploadAttachmentArgs) -> Result<(), ErrorObject> {
        let bytes = decode(&args.data, "data")?;
        let upload = (args.session.clone(), args.upload.clone());
        self.chunks.entry(upload).or_default().extend(bytes);
        Ok(())
    }

    /// The upload has all of its bytes, and `attachment` for its id.
    pub(crate) fn upload_ends(&mut self, args: &UploadAttachmentArgs, attachment: &str) {
        let bytes = self.chunks.remove(&(args.session.clone(), args.upload.clone()));
        if let (Some(session), Some(bytes)) = (&args.session, bytes) {
            self.uploads.insert(attachment.to_owned(), (session.clone(), bytes));
        }
    }

    pub(crate) fn write_upload(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: WriteSessionUploadArgs = parse(args)?;
        let upload = self.uploads.get(&args.attachment);
        let bytes = upload.filter(|(session, _)| *session == args.session);
        let (_, bytes) = bytes
            .ok_or_else(|| refused("attachment", "The session has no such upload."))?
            .clone();
        let size = bytes.len();
        let workspace = &mut self.session_mut(&args.session)?.workspace;
        let sha256 = workspace.write(&args.path, bytes, args.base_sha256.0.as_deref(), u32::MAX)?;
        self.uploads.remove(&args.attachment);
        after.push(Effect::Changed { session: args.session });
        Ok(json!({"sha256": sha256, "size": size}))
    }

    pub(crate) fn pull_requests(&self, args: &Value) -> Answer {
        let SessionArgs { session } = parse(args)?;
        self.pull_requests_of(&session)
    }

    /// The fake's agent pushes no branch.
    fn pull_requests_of(&self, session: &str) -> Answer {
        let linked = self.session(session)?.pull_requests.iter();
        let linked: Vec<Value> = linked.map(|url| json!({"url": url})).collect();
        Ok(json!({"pullRequests": linked, "pushedBranches": []}))
    }

    pub(crate) fn change_pull_requests(&mut self, args: &Value) -> Answer {
        let args: ChangeSessionPullRequestsArgs = parse(args)?;
        let session = self.session_mut(&args.session)?;
        let is_link = |url: &String| url.starts_with("https://") || url.starts_with("http://");
        match args.change {
            PullRequestsChange::Found { url } if !is_link(&url) => {
                return Err(refused("change", "A pull request is a web address."));
            }
            // No session of the fake has a branch of its own.
            PullRequestsChange::Found { .. } => {}
            PullRequestsChange::Attach { urls } => {
                if !urls.iter().all(is_link) {
                    return Err(refused("change", "A pull request is a web address."));
                }
                for url in urls {
                    if !session.pull_requests.contains(&url) {
                        session.pull_requests.push(url);
                    }
                }
            }
            PullRequestsChange::Detach { urls } => session.pull_requests.retain(|url| !urls.contains(url)),
            PullRequestsChange::Merged { archive, .. } => {
                let free = session.running.is_none() && session.prompts.is_empty();
                if let Some(listing) = session.listing().filter(|_| free) {
                    listing.insert("settled".into(), true.into());
                    if archive {
                        session.row.insert("archived".into(), true.into());
                    }
                }
            }
        }
        self.pull_requests_of(&args.session)
    }

    /// The project that a call names, or the one of the session it names.
    fn named_project(&self, project: Option<String>, session: Option<String>) -> Result<String, ErrorObject> {
        match (project, session) {
            (Some(project), None) if self.projects.iter().any(|known| known.id == project) => Ok(project),
            (Some(_), None) => Err(refused("project", "There is no such project.")),
            (None, Some(session)) => {
                let project = self.session(&session)?.row.get("project").and_then(Value::as_str);
                let none = || refused("session", "The session has no project.");
                project.map(str::to_owned).ok_or_else(none)
            }
            _ => Err(refused("project", "Name a project or a session.")),
        }
    }

    pub(crate) fn commands(&self, args: &Value) -> Answer {
        let args: GetProjectCommandsArgs = parse(args)?;
        let project = self.named_project(args.project, args.session)?;
        let commands = self.project_commands.get(&project).cloned().unwrap_or_default();
        Ok(json!({"commands": commands}))
    }

    pub(crate) fn set_commands(&mut self, args: &Value) -> Answer {
        let args: SetProjectCommandsArgs = parse(args)?;
        let project = self.named_project(args.project, args.session)?;
        let commands = trimmed(args.commands)?;
        self.project_commands.insert(project, commands.clone());
        Ok(json!({"commands": commands}))
    }
}
