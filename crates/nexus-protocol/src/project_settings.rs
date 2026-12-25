//! A project of the engine's computer, as its person keeps it, under the `projectSettings` feature: its name, its place in
//! the list, its setup script and what its agents share.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::rows::Project;
use crate::shared_memory::ProjectMemory;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetProjectSettingsArgs {
    pub project: String,
}

/// Each absent field keeps what it has. The engine refuses the whole change or makes all of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProjectArgs {
    pub project: String,
    /// Its name in the list. Its folder keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    /// As in [`ProjectSettings::setup`]. A blank one takes the script away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    /// Makes the folder the person's own copy of this project of their organization, under the `cloudProjects` feature.
    /// A blank one takes the folder out of its project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<String>,
    /// Only for a server with the `sharedMemory` feature. The notes there are stay where they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_memory: Option<ProjectMemory>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemoveProjectArgs {
    pub project: String,
    pub idempotency_key: String,
}

/// A project as the engine keeps it, with no space around the name and the script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSettings {
    pub project: Project,
    pub pinned: bool,
    /// `listProjects` leaves out an archived project. Its sessions and files stay.
    pub archived: bool,
    /// The shell script that runs in each new worktree of the project before the agent's first turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    /// The names of the secrets that [`Project::cloud`] has. A cloud session gets them, and a session here does not.
    /// Empty: that project has none of its own. Absent: the folder has no `cloud`, or the engine could not ask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_secrets: Option<Vec<String>>,
    /// Only from a server with the `sharedMemory` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_memory: Option<ProjectMemory>,
}
