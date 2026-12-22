//! Rows: the facts about a person, their organizations, projects, sessions and models.
//! A row holds facts only. Words such as "Needs you" come from view models, not from the server.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::Time;

/// One session, as lists and `getSession` give it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionRow {
    /// Opaque. Do not parse it.
    pub id: String,
    pub kind: SessionKind,
    pub title: String,
    pub state: SessionState,
    /// A turn is running.
    pub busy: bool,
    /// The prompts that wait on a person.
    pub open_prompts: u32,
    /// The messages that wait in the queue.
    pub queued: u32,
    #[serde(rename = "where")]
    pub place: Place,
    pub org: Option<String>,
    pub project: Option<String>,
    /// The agent's id, such as `claude`. Kept as text: the catalog of agents grows.
    pub agent: Option<String>,
    pub model: Option<String>,
    /// The session that started this one, when an agent delegated it.
    pub parent: Option<String>,
    pub archived: bool,
    pub created_at: Time,
    pub updated_at: Time,
    /// When a person last acted on it: made it, or sent it a message or a command. What an agent does never changes it.
    /// Absent: use `createdAt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acted_at: Option<Time>,
    /// When a person last had a reason to look: a turn ended, or the agent asked something. Absent: use `updatedAt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attention_at: Option<Time>,
}

open_enum! {
    /// `code` is an agent session on an engine. `chat` is a Nexus chat that Gateway runs.
    pub enum SessionKind {
        Code = "code",
        Chat = "chat",
    }
}

open_enum! {
    /// Where a session is in its life. `stopped` and `failed` are final.
    pub enum SessionState {
        Starting = "starting",
        Running = "running",
        Stopped = "stopped",
        Failed = "failed",
    }
}

/// Where a session runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Place {
    pub kind: PlaceKind,
    /// The machine, for a cloud or server session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

open_enum! {
    /// A cloud machine, the person's own computer, or a server they reach over SSH.
    pub enum PlaceKind {
        Cloud = "cloud",
        Local = "local",
        Server = "server",
    }
}

/// The person a connection acts for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Person {
    pub id: String,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// An organization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Org {
    pub id: String,
    pub name: String,
    /// Its handle in addresses, when it has one.
    pub handle: Option<String>,
}

/// A project. On an engine, a local project is a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub org: Option<String>,
}

/// An agent the person can pick, and its models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentModels {
    /// The agent's id, such as `claude`.
    pub agent: String,
    pub name: String,
    pub models: Vec<Model>,
}

/// One model of an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// The agent's default model.
    #[serde(default)]
    pub default: bool,
}
