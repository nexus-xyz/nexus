//! A project of this computer over the core protocol: its start from a folder, its name, its pin and archive, its setup
//! script, and its end.
//!
//! None from a function here means that the engine did not do it, so the caller goes the older way.

use std::path::Path;

use nexus_protocol::args::AddProjectArgs;
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{AddProject, RemoveProject, UpdateProject};
use nexus_protocol::project_settings::{ProjectSettings, RemoveProjectArgs, UpdateProjectArgs};
use nexus_protocol_client::Client;
use nexus_remote::engine::Engine;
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
        let offers = |client: &Client| {
            client
                .hello()
                .is_some_and(|hello| hello.features.contains(&Feature::ProjectSettings))
        };
        self.client().filter(offers)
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
