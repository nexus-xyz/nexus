//! A project of this computer over the core protocol: its start from a folder, its name, its pin and archive, its setup
//! script, and its end. Also the folders that a person looks through for one to add.
//!
//! None from a function here means that the engine did not do it, so the caller goes the older way.

use std::path::Path;

use nexus_protocol::args::AddProjectArgs;
use nexus_protocol::folders::{Folder, ListFoldersArgs};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{
    AddProject, AnswerProjectTrust, GetProjectTrust, ListFolders, Operation, RemoveProject, UpdateProject,
};
use nexus_protocol::project_settings::{ProjectSettings, RemoveProjectArgs, UpdateProjectArgs};
use nexus_protocol::project_trust::{AnswerProjectTrustArgs, GetProjectTrustArgs, ProjectTrust};
use nexus_protocol_client::{CallError, Client};
use nexus_remote::engine::Engine;
use nexus_workbench::dirs::{Dir, Dirs};
use serde_json::Value;

use super::local_commands::change;
use super::related_sessions::refused;
use super::session_logs::SessionLogs;

/// The change of project `id` that `fill` makes. It keeps the rest.
pub(super) fn update(id: String, fill: impl FnOnce(&mut UpdateProjectArgs)) -> UpdateProjectArgs {
    let mut args = UpdateProjectArgs {
        project: id,
        idempotency_key: Client::new_key(),
        ..UpdateProjectArgs::default()
    };
    fill(&mut args);
    args
}

fn dir(folder: Folder) -> Dir {
    Dir {
        name: folder.name,
        branch: folder.branch,
        project_id: folder.project,
    }
}

/// Adds the folder at `path`, which the person picked, and answers with the project's id. `still`: whether it may go out.
pub(super) async fn add(
    logs: &SessionLogs,
    older: &Engine,
    path: String,
    still: &(dyn Fn() -> bool + Send + Sync),
) -> Result<String, String> {
    match logs.add_project(&path, still).await {
        Some(added) => added,
        None => {
            let added = older.project_add_guarded(path, true, Some(still)).await;
            added.map(|project| project.id)
        }
    }
}

/// `getProjectTrust` and `answerProjectTrust`, by their own names: no older call has them. None for any other call.
/// `older`: this app's own workbench, when no engine serves them.
pub(super) async fn trust_call(
    logs: &SessionLogs,
    older: &Engine,
    name: &str,
    args: &Value,
) -> Option<Result<Value, String>> {
    let read = name == GetProjectTrust::INFO.name;
    if !read && name != AnswerProjectTrust::INFO.name {
        return None;
    }
    let mut args = args.clone();
    if !read {
        args["idempotencyKey"] = Client::new_key().into();
    }
    let done = match read {
        true => read_trust(logs, older, args).await,
        false => answer_trust(logs, older, args).await,
    };
    Some(done.and_then(|trust| serde_json::to_value(trust).map_err(|error| error.to_string())))
}

const NO_TRUST: &str = "The Nexus service on this computer is too old for this. Restart Nexus to update it.";

async fn read_trust(logs: &SessionLogs, older: &Engine, args: Value) -> Result<ProjectTrust, String> {
    let args: GetProjectTrustArgs = serde_json::from_value(args).map_err(|error| error.to_string())?;
    if let Some(client) = logs.offering(&Feature::ProjectTrust) {
        return client
            .call::<GetProjectTrust>(&args)
            .await
            .map_err(|error| match error {
                CallError::Refused(error) => error.message,
                _ => "Nexus did not answer. Try again.".into(),
            });
    }
    if older.remote().is_some() {
        return Err(NO_TRUST.into());
    }
    let read = older.workbench().get_project_trust(args).await;
    read.map_err(|problem| problem.message)
}

async fn answer_trust(logs: &SessionLogs, older: &Engine, args: Value) -> Result<ProjectTrust, String> {
    let args: AnswerProjectTrustArgs = serde_json::from_value(args).map_err(|error| error.to_string())?;
    if let Some(client) = logs.offering(&Feature::ProjectTrust) {
        return match change::<AnswerProjectTrust>(&client, &args, || true).await {
            Ok(trust) => Ok(trust),
            Err(not) => refused(not).unwrap_or_else(|| Err(NO_TRUST.into())),
        };
    }
    if older.remote().is_some() {
        return Err(NO_TRUST.into());
    }
    let answered = older.workbench().answer_project_trust(args).await;
    answered.map_err(|problem| problem.message)
}

impl SessionLogs {
    async fn add_project(
        &self,
        path: &str,
        still: &(dyn Fn() -> bool + Send + Sync),
    ) -> Option<Result<String, String>> {
        // The older way says what is wrong with any other path.
        if !path.starts_with('~') && !Path::new(path).is_absolute() {
            return None;
        }
        let args = AddProjectArgs {
            folder: path.into(),
            picked: true,
            idempotency_key: Client::new_key(),
        };
        let client = self.client()?;
        match change::<AddProject>(&client, &args, still).await {
            Ok(added) => Some(Ok(added.project.id)),
            Err(not) => refused(not),
        }
    }

    /// The connection to an engine that has these operations.
    fn projects(&self) -> Option<Client> {
        self.offering(&Feature::ProjectSettings)
    }

    /// The connection to an engine that lists `feature`.
    fn offering(&self, feature: &Feature) -> Option<Client> {
        let offers = |client: &Client| client.hello().is_some_and(|hello| hello.features.contains(feature));
        self.client().filter(offers)
    }

    /// The folders in `path`.
    pub(super) async fn folders(&self, path: &str) -> Option<Result<Dirs, String>> {
        let client = self.offering(&Feature::Folders)?;
        match client.call::<ListFolders>(&ListFoldersArgs { path: path.into() }).await {
            Ok(listed) => Some(Ok(Dirs {
                path: listed.path,
                branch: listed.branch,
                project_id: listed.project,
                dirs: listed.folders.into_iter().map(dir).collect(),
                truncated: listed.truncated,
            })),
            Err(CallError::Refused(error)) if error.code == "invalid_request" => Some(Err(error.message)),
            // It changes nothing, so it can go another way.
            Err(_) => None,
        }
    }

    /// Makes the change, and answers with the project as the engine now has it.
    pub(super) async fn update_project(&self, args: UpdateProjectArgs) -> Option<Result<ProjectSettings, String>> {
        let client = self.projects()?;
        match change::<UpdateProject>(&client, &args, || true).await {
            Ok(settings) => Some(Ok(settings)),
            Err(not) => refused(not),
        }
    }

    /// The older call `wb_project_remove` with its older answer. None also for any other call.
    pub(super) async fn project_call(&self, name: &str, args: &Value) -> Option<Result<Value, String>> {
        if name != "wb_project_remove" {
            return None;
        }
        let args = RemoveProjectArgs {
            project: args["projectId"].as_str()?.into(),
            idempotency_key: Client::new_key(),
        };
        let client = self.projects()?;
        match change::<RemoveProject>(&client, &args, || true).await {
            Ok(_) => Some(Ok(Value::Null)),
            Err(not) => refused(not),
        }
    }
}

#[cfg(test)]
#[path = "local_projects_tests.rs"]
mod tests;
