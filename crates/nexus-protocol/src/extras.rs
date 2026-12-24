//! What a session's own app does besides files, changes and git, under the `workspaceExtras` feature: it saves a large
//! file, keeps the session's pull requests, and keeps its project's commands. Only the owner calls these.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::wire::Time;
use crate::workspace::BaseHash;

/// Writes the file that `uploadAttachment` took. It is for a file over `limits.fileBytes`, which `writeSessionFile`
/// refuses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WriteSessionUploadArgs {
    pub session: String,
    pub path: String,
    /// The id that `uploadAttachment` answered, for an upload to this same session. A write that worked uses it up.
    pub attachment: String,
    pub base_sha256: BaseHash,
    pub idempotency_key: String,
}

/// What a session has of pull requests, on any repository.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionPullRequests {
    /// The pull requests that are linked to the session, the latest last.
    #[serde(default)]
    pub pull_requests: Vec<LinkedPullRequest>,
    /// The branches the session's agent pushed, oldest first. An app finds the pull request of each with them.
    #[serde(default)]
    pub pushed_branches: Vec<PushedBranch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LinkedPullRequest {
    pub url: String,
}

/// A branch on a repository, such as `feat` on `github.com` and `owner/name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PushedBranch {
    pub host: String,
    pub repository: String,
    pub branch: String,
    /// When the agent first pushed it.
    pub at: Time,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSessionPullRequestsArgs {
    pub session: String,
    pub change: PullRequestsChange,
    pub idempotency_key: String,
}

/// What happens to a session's pull requests. None of it is activity of the session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PullRequestsChange {
    /// The app found the pull request of the session's own branch. The session links it, and a settled session comes
    /// back. Nothing changes when the session has no branch of its own, or has the pull request already.
    Found { url: String },
    /// Links these. One that is linked already stays where it is.
    Attach { urls: Vec<String> },
    /// Takes these off the session.
    Detach { urls: Vec<String> },
    /// The session's pull request with this number merged. A session with no work left settles, once for each merge.
    Merged {
        number: u32,
        /// It goes to the archive too.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        archive: bool,
    },
}

/// The project whose commands an app reads: `project`, or the one of `session`. A call names one of the two. Gateway
/// takes a session only, because each computer keeps its own commands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetProjectCommandsArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetProjectCommandsArgs {
    /// As in `getProjectCommands`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The whole list, in the person's order. It replaces the one before.
    pub commands: Vec<ProjectCommand>,
    pub idempotency_key: String,
}

/// The commands as the server keeps them, with the space around each name and command taken off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectCommands {
    pub commands: Vec<ProjectCommand>,
}

/// A named shell command that a person starts in a session's terminal. The server only keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectCommand {
    /// The app's own, and the same after a rename. No two commands of a project share an id, a name or a shortcut.
    pub id: String,
    pub name: String,
    pub command: String,
    /// The key that starts it, such as `Mod+Alt+Shift+KeyR`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
}
