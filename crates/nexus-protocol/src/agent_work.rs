//! What a session's own app does with the work of its agent, under the `agentWork` feature: the agent's tasks, its
//! context, its connection, the project's setup, and the files and the folder it works on. Only the owner calls these.

use nexus_session_types::event::SessionConnection;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::{Bytes, Seq};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeTaskArgs {
    pub session: String,
    pub change: TaskChange,
    pub idempotency_key: String,
}

/// What happens to a task of the agent: a sub-agent, or a command it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TaskChange {
    /// Stops it. One that ended already is no error.
    Stop {
        /// The task's id in the session's events.
        task: String,
    },
    /// The agent goes on while the command runs.
    Background {
        /// The command's tool call: its id in the session's events.
        tool_call: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChangeTaskAnswer {
    /// After `background`: false when the agent did not move the command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backgrounded: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadTaskOutputArgs {
    pub session: String,
    /// The id of a command in the background.
    pub task: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadTaskOutputAnswer {
    /// The end of what the command wrote, at most 8 KiB.
    pub output: String,
    /// All that it wrote so far.
    pub total_bytes: Bytes,
    /// `output` does not have all of it.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompactSessionArgs {
    pub session: String,
    /// What the summary must keep. Absent: the agent decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetSessionConnectionAnswer {
    #[schemars(schema_with = "connection")]
    pub connection: Box<SessionConnection>,
}

fn connection(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "object",
        "description": "What the agent's process reports now, as in the `connection` event: its model, who pays, its account, MCP servers, skills and plugins.",
        "additionalProperties": true
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSessionFilesArgs {
    pub session: String,
    /// The `turnEnd` event whose files come back: its `seq`.
    pub after: Seq,
    /// Only counts the files, and names those that would stay and those that would lose a change.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSessionFilesAnswer {
    /// How many files changed, or would change.
    pub files: u32,
    /// Files that stay as they are, for nothing shows that the agent made them so: their paths in the session's
    /// folder, 200 at most. Without it, none stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stayed: Vec<String>,
    /// How many stay.
    #[serde(default, skip_serializing_if = "none")]
    pub stayed_count: u32,
    /// The files that changed after the agent's last turn, and lose that change because an older one comes back. Nothing
    /// shows who changed them. At most 200 paths.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edited: Vec<String>,
    /// How many files lose such a change. Absent: this server does not say, so there can be some.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_count: Option<u32>,
}

fn none(count: &u32) -> bool {
    *count == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSessionWorktreeArgs {
    pub session: String,
    pub change: WorktreeChange,
    pub idempotency_key: String,
}

open_enum! {
    pub enum WorktreeChange {
        /// The session goes from its project's folder to a new worktree, with the changes that are not committed.
        Move = "move",
        /// The session's worktree goes off the disk. It is refused when work would be lost.
        Remove = "remove",
    }
}
