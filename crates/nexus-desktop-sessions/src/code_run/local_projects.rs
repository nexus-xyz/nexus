//! A project of this computer, changed over the core protocol: its name, its pin and archive, its setup script, and its
//! end.
//!
//! None from a function here means that the engine did not do it, so the caller goes the older way.

use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{RemoveProject, UpdateProject};
use nexus_protocol::project_settings::{ProjectSettings, RemoveProjectArgs, UpdateProjectArgs};
use nexus_protocol_client::Client;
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

impl SessionLogs {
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
