//! The list of projects as it changes, and the clones that become projects, under the `projects` feature.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::ErrorObject;
use crate::open_enum;
use crate::rows::Project;

/// `projectsChanged`: projects in the same way as `sessionsChanged`, archived ones too.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectsChanged {
    #[serde(default)]
    pub reset: bool,
    #[serde(default)]
    pub more: bool,
    #[serde(default)]
    pub projects: Vec<Project>,
    /// The ids of projects that are gone, or that the person can no longer see.
    #[serde(default)]
    pub removed: Vec<String>,
    /// The clones that changed, each by its `id`. After a `reset`: those that run, and those that ended a short time
    /// ago. Only a Nexus app on the engine gets them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clones: Vec<ProjectClone>,
}

/// A repository that the engine clones into a new folder, to add it as a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CloneProjectArgs {
    /// The repository's URL, or GitHub's `owner/name`.
    pub source: String,
    /// The folder on the engine's computer that gets the clone's own folder, as a full path. `~` stands for the
    /// person's home folder. Absent: the home folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
    pub idempotency_key: String,
}

/// A project of the person's organization, whose repositories the engine clones into one folder. The folder becomes
/// the person's own copy of the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CloneCloudProjectArgs {
    /// The project's id at Gateway.
    pub cloud: String,
    /// The folder that gets the project's folder, as in [`CloneProjectArgs::into`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CloneProjectAnswer {
    pub clone: ProjectClone,
}

/// Where a clone stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProjectClone {
    pub id: String,
    /// The repository as `cloneProject` named it, with no credentials. The project's name for `cloneCloudProject`.
    pub source: String,
    pub state: CloneState,
    /// What git does now, such as `Receiving objects`. Only while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// How far that stage is, from 0 to 100. Absent: git does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    /// The id of the project it became.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorObject>,
    /// The organization's project that `cloneCloudProject` named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<String>,
    /// Each repository of that project, in the project's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repositories: Vec<RepositoryClone>,
    /// Why the setup of that project's folder failed. The project is there all the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_error: Option<ErrorObject>,
}

/// One repository of a project that the engine clones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RepositoryClone {
    /// GitHub's `owner/name`.
    pub source: String,
    pub state: RepositoryCloneState,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorObject>,
}

open_enum! {
    /// How the clone of one repository goes.
    pub enum RepositoryCloneState {
        Waiting = "waiting",
        Running = "running",
        /// It is in the folder. It can be there from an earlier clone.
        Done = "done",
        Failed = "failed",
    }
}

open_enum! {
    /// How a clone goes.
    pub enum CloneState {
        Running = "running",
        /// The clone is a project: `project` names it.
        Done = "done",
        /// There is no new project. `error` says why.
        Failed = "failed",
    }
}
