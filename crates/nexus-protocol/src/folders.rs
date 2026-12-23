//! The folders of the engine's computer, under the `folders` feature: a person looks for the one to add as a project.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListFoldersArgs {
    /// A full path. `~` stands for the person's home folder, and so does an empty path.
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListFoldersAnswer {
    /// The folder's full path.
    pub path: String,
    /// Its git branch, when it is a repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The id of the project it is already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The folders in it by name, hidden ones last.
    pub folders: Vec<Folder>,
    /// There are more folders than the engine lists.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Folder {
    pub name: String,
    /// As in [`ListFoldersAnswer::branch`]. A short commit when it is on no branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}
