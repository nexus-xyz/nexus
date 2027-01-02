//! Rows: the facts about a person, their organizations, projects, sessions and models.
//! A row holds facts only. Words such as "Needs you" come from view models, not from the server.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::custom_agents::SessionCustomAgent;
use crate::details::SessionDetails;
use crate::facts::LastTurn;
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
    /// `null`: a session with no project. Its files are in a folder that the server keeps for such sessions.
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
    /// Where people put it in their lists. A server that keeps this sends it on every row, also when all is off.
    /// Absent: `updateSession` does not take `pinned`, `settled` or `snoozedUntil` here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listing: Option<Listing>,
    /// How hard the agent thinks, such as `high`. Absent: the model's default when `mode` is there, else not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// What the agent may do on its own, such as `plan` or `acceptEdits`. A server that knows it always sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Fast mode: faster answers at a higher price. `configureSession` changes it.
    /// Absent: this session cannot have it, because of its agent, its model or who pays, or the server does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fast: Option<bool>,
    /// A short name that no other session has, for people and agents to call it by. Empty: it has none.
    /// A server that keeps names sends it on every row. Absent: `updateSession` does not take `name` here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// How the latest turn ended. Absent while a turn runs, and when none ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_turn: Option<LastTurn>,
    /// The session that this one is a fork of. It may be deleted since. Absent: it is no fork.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork_of: Option<String>,
    /// The person's plan refused the last turn at its usage limit. Absent once they send a message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limited: Option<Limited>,
    /// What still runs after the turn ended. Absent while a turn runs, and when nothing does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
    /// A wake-up the agent set for itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake: Option<Wake>,
    /// The session that handed its work to this one, as it was then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff_from: Option<HandoffFrom>,
    /// The agent of the person's own that it runs on. `agent` is then `acp`. Only an app that lists the `customAgents`
    /// feature gets such a session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_agent: Option<SessionCustomAgent>,
    /// More facts, in a list that asked for `details`. A server without the `sessionDetails` feature never sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Box<SessionDetails>>,
    /// It started with `incognito`: the server keeps nothing of it after it closes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub incognito: bool,
}

/// Where people put a session in their lists. It belongs to the session, so every person and device sees the same.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    /// Held at the top of its project.
    pub pinned: bool,
    /// Done with: out of the active list, and at rest. A person's message or a new turn brings it back.
    pub settled: bool,
    /// Out of the active list until this time. A time in the past is awake.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<Time>,
}

/// A turn that the person's plan stopped at its usage limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Limited {
    /// When the limit resets. Absent: the agent did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<Time>,
    /// The session goes on by itself at `resetsAt`. `updateSession` changes it with `continueAtReset`.
    pub scheduled: bool,
    /// The plan's maker would take the next call from the person's paid credits. So messages wait for the reset, until
    /// the person picks the credits: `configureSession` with `via` `planCredits`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub credits: bool,
}

/// What a session's agent left running past its turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Background {
    /// The agent waits on some of it, so the session goes on by itself. False: only commands such as a dev server run.
    pub waits: bool,
    /// How many things the agent waits on, `sessions` included. 0 while `waits`: the agent did not say what.
    pub waiting: u32,
    /// How many commands only run.
    pub running: u32,
    /// The first 20: what the agent waits on, then the rest, each oldest first.
    pub work: Vec<BackgroundWork>,
    /// The sessions the agent waits on.
    pub sessions: Vec<String>,
}

/// One sub-agent or command that runs past its turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWork {
    pub kind: BackgroundKind,
    /// The sub-agent's task, or the command. Empty: the agent did not say.
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Time>,
    /// Its end wakes the agent.
    pub waits: bool,
}

open_enum! {
    /// A sub-agent, or a command.
    pub enum BackgroundKind {
        Agent = "agent",
        Shell = "shell",
    }
}

/// A wake-up that a session's agent set for itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Wake {
    pub at: Time,
    pub set_at: Time,
    /// Why, in the agent's words. Empty: it gave no reason.
    pub reason: String,
}

/// The session that handed its work to another one, as it was then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HandoffFrom {
    pub session: String,
    pub title: String,
    pub agent: String,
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
    /// The machine, for a cloud or server session, or the computer, for a local session that Gateway serves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// The computer's name, for people. Only on a local session that Gateway serves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether the computer is connected to Gateway now. False: the rest of the row is what Gateway last stored.
    /// Only on a local session that Gateway serves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online: Option<bool>,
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

/// A project. On an engine, a local project is a folder. A server with the `projects` feature sends the optional facts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub org: Option<String>,
    /// Its folder is in a git repository. Absent: the server does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<bool>,
    /// The repositories it holds, the main one first, as `github.com/acme/web`: the host in lower case, with no scheme,
    /// no credentials and no `.git`. A remote that is a folder is left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repositories: Vec<String>,
    /// Held at the top of the list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// Out of the list. Its sessions and files stay.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// The id of the organization's project that this folder is the person's own copy of. An engine with the
    /// `cloudProjects` feature sends it, for the organization the person is signed in to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<String>,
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
