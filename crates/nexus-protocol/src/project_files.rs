//! A project's files before any session runs in it (the `projectFiles` feature): an app names them in the first
//! message of a new session.
//!
//! The project is one on the engine's computer, by its id. Only its owner may search it: the call is internal, so a
//! person a session is shared with gets `owner_only`. A path is relative to the project's folder, and never absolute.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::workspace::SearchBy;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchProjectFilesArgs {
    /// The project's id on the engine's computer.
    pub project: String,
    /// Plain text. It matches in any letter case.
    pub query: String,
    /// Only `name`: files whose path holds the query.
    pub by: SearchBy,
    /// The organization's project's repositories, as GitHub's `owner/name`, in the project's order. Given: only the
    /// files in the project folder's clones of these repositories match, and each match has its `cloudPath`. A
    /// clone is a folder right inside the project's folder whose `origin` is the repository, or the project's folder
    /// itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repositories: Vec<String>,
    /// The `next` of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// At most `limits.searchMatches`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SearchProjectFilesAnswer {
    /// By `path`.
    pub matches: Vec<ProjectFileMatch>,
    /// The cursor of the next page. Absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// One file of the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFileMatch {
    /// Relative to the project's folder: where a session on this computer finds the file.
    pub path: String,
    /// Where a cloud session of the organization's project finds the file: its repository's folder, as the cloud
    /// machine names it, then the path in the repository. Only with `repositories`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_path: Option<String>,
    /// Git tracks the file, so a fresh clone of its repository has it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tracked: bool,
    /// Git ignores the file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignored: bool,
}
