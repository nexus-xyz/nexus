//! What a folder needs before its work can go anywhere, under the `gitSetup` feature: a repository, a name to commit
//! with, a remote, and the words of a commit or a pull request. Only the owner calls these.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;

/// A remote of a repository, such as `origin` at `owner/name` on `github.com`. It never has the URL, which can hold a
/// password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GitRemote {
    pub name: String,
    /// Absent, as `repository`, for a remote that is a folder or has another kind of URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
}

/// Whose name a commit in the session's folder has. Both absent: git knows no name, and refuses to commit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GitIdentity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

/// The name and email for every repository on the computer that has none of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetGitIdentityArgs {
    pub name: String,
    pub email: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DraftSessionTextArgs {
    pub session: String,
    /// `commit` is a commit of every change, or of `files`. `pullRequest` is the pull request of the session's own
    /// branch, with what is not committed yet, or only `files` of it.
    pub kind: DraftKind,
    /// For a commit: a repository inside the session's folder, by its path in `repositories` of `getSessionGit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// For a commit of only these files, as in the `commit` action, or a pull request that commits only them. Only for
    /// a server with the `commitFiles` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
}

open_enum! {
    /// What the words are for.
    pub enum DraftKind {
        Commit = "commit",
        PullRequest = "pullRequest",
    }
}

/// Words for the person to read and change. Nothing is committed or opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DraftSessionTextAnswer {
    /// The whole message of a commit, or the title of a pull request.
    pub title: String,
    /// The description of a pull request, in Markdown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
}
