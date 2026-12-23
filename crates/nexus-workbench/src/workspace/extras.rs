//! The core protocol's `workspaceExtras` operations: a large save, a session's pull requests, and its project's
//! commands. The handlers of the older `wb_*` calls do the work. The caller checks that its client may see the session.

use nexus_protocol::extras::{
    GetProjectCommandsArgs, LinkedPullRequest, ProjectCommand, ProjectCommands, PullRequestsChange,
    PushedBranch as Pushed, SessionPullRequests, SetProjectCommandsArgs, WriteSessionUploadArgs,
};
use nexus_protocol::workspace::WriteSessionFileAnswer;

use super::{Found, Problem, files};
use crate::api::Api;
use crate::scripts::ProjectScript;
use crate::turn_results::wire_time;
use crate::{Workbench, attachments};

fn failed(reason: String) -> Problem {
    Problem::failed(reason)
}

/// A link that an app opens in a browser.
fn is_web_address(url: &str) -> bool {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.contains(|c: char| c.is_whitespace() || c.is_control()))
}

fn kept(scripts: Vec<ProjectScript>) -> ProjectCommands {
    let command = |script: ProjectScript| ProjectCommand {
        id: script.id,
        name: script.name,
        command: script.command,
        shortcut: script.shortcut,
    };
    ProjectCommands {
        commands: scripts.into_iter().map(command).collect(),
    }
}

impl Workbench {
    /// Runs `work` off the async threads.
    pub(super) async fn off_thread<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Workbench) -> Found<T> + Send + 'static,
    ) -> Found<T> {
        let workbench = self.clone();
        nexus_task::spawn_blocking(move || work(&workbench))
            .await
            .map_err(|error| failed(error.to_string()))?
    }

    /// `getSessionPullRequests`.
    pub async fn session_pull_requests(&self, session: String) -> Found<SessionPullRequests> {
        self.off_thread(move |workbench| workbench.pull_requests_of(&session))
            .await
    }

    fn pull_requests_of(&self, session: &str) -> Found<SessionPullRequests> {
        let summary = self.record(session).map_err(failed)?.summary;
        let linked = summary.pulls().into_iter();
        let pushed = self.pushed_branches(session).map_err(failed)?.into_iter();
        Ok(SessionPullRequests {
            pull_requests: linked.map(|url| LinkedPullRequest { url: url.to_owned() }).collect(),
            pushed_branches: pushed
                .map(|(branch, at)| Pushed {
                    host: branch.host,
                    repository: branch.repository,
                    branch: branch.branch,
                    at: wire_time(at),
                })
                .collect(),
        })
    }

    /// `changeSessionPullRequests`.
    pub async fn change_session_pull_requests(
        &self,
        session: String,
        change: PullRequestsChange,
    ) -> Found<SessionPullRequests> {
        self.off_thread(move |workbench| {
            let links = match &change {
                PullRequestsChange::Found { url } => std::slice::from_ref(url),
                PullRequestsChange::Attach { urls } => urls,
                // Any link can go, and a merge names none.
                PullRequestsChange::Detach { .. } | PullRequestsChange::Merged { .. } => &[],
            };
            if let Some(link) = links.iter().find(|link| !is_web_address(link)) {
                return Err(Problem::argument("change", format!("{link} is not a web address.")));
            }
            let done = match change {
                PullRequestsChange::Found { url } => workbench.link_pull_request(&session, &url).map(drop),
                PullRequestsChange::Attach { urls } => workbench.attach_pull_requests(&session, &urls).map(drop),
                PullRequestsChange::Detach { urls } => workbench.detach_pull_requests(&session, &urls).map(drop),
                PullRequestsChange::Merged { number, archive: true } => {
                    workbench.archive_merged(&session, number.into()).map(drop)
                }
                PullRequestsChange::Merged { number, .. } => workbench.settle_merged(&session, number.into()).map(drop),
            };
            // Such as a review, whose pull request cannot change.
            done.map_err(|reason| Problem::argument("change", reason))?;
            workbench.pull_requests_of(&session)
        })
        .await
    }

    /// The project that a call names, or the one of the session it names.
    fn named_project(&self, project: Option<String>, session: Option<String>) -> Found<String> {
        let (project, unknown) = match (project, session) {
            (Some(project), None) => {
                let none = Problem::argument("project", "This computer has no such project.");
                (project, none)
            }
            (None, Some(session)) => {
                let project = self.record(&session).map_err(failed)?.summary.project_id;
                (project, Problem::argument("session", "The session has no project."))
            }
            _ => return Err(Problem::argument("project", "Name a project or a session.")),
        };
        // A session with no project says so with an empty id.
        match self.store().project(&project).map_err(failed)? {
            Some(_) if !project.is_empty() => Ok(project),
            _ => Err(unknown),
        }
    }

    /// `getProjectCommands`.
    pub async fn project_commands(&self, args: GetProjectCommandsArgs) -> Found<ProjectCommands> {
        self.off_thread(move |workbench| {
            let project = workbench.named_project(args.project, args.session)?;
            workbench.project_scripts(&project).map(kept).map_err(failed)
        })
        .await
    }

    /// `setProjectCommands`.
    pub async fn set_project_commands(&self, args: SetProjectCommandsArgs) -> Found<ProjectCommands> {
        self.off_thread(move |workbench| {
            let project = workbench.named_project(args.project, args.session)?;
            let script = |command: ProjectCommand| ProjectScript {
                id: command.id,
                name: command.name,
                command: command.command,
                shortcut: command.shortcut,
            };
            let scripts = args.commands.into_iter().map(script).collect();
            let saved = workbench.set_project_scripts(&project, scripts);
            saved.map(kept).map_err(|reason| Problem::argument("commands", reason))
        })
        .await
    }
}

impl Api {
    /// `writeSessionUpload`: a write that worked uses the upload up.
    pub async fn write_session_upload(&self, args: WriteSessionUploadArgs) -> Found<WriteSessionFileAnswer> {
        let uploads = self.attachments_root().map_err(failed)?;
        let session = args.session.clone();
        self.workbench()
            .in_folder(&session, move |root| {
                let none =
                    |_| Problem::argument("attachment", format!("The session has no upload {}.", args.attachment));
                let (_, upload) = attachments::about(&uploads, &args.session, &args.attachment).map_err(none)?;
                let content = std::fs::read(&upload).map_err(|error| none(error.to_string()))?;
                let written = files::write_bytes(root, &args.path, &content, &args.base_sha256)?;
                // One that stays is deleted with the other old uploads.
                let _ = attachments::cancel(&uploads, Some(&args.session), &args.attachment);
                Ok(written)
            })
            .await
    }
}
