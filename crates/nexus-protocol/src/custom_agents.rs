//! The person's own agents, under the `customAgents` feature: a program on their computer that speaks ACP. An agent can
//! propose one. It runs only after the person reviewed it whole and approved it, and only on that computer.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;

/// The approved agents of the person who is signed in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListCustomAgentsAnswer {
    pub agents: Vec<CustomAgent>,
}

/// An agent that the person approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CustomAgent {
    pub id: String,
    pub name: String,
    /// The program's file name and its arguments, on one line.
    pub command: String,
    /// Why it cannot start now, for people. Absent: it can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// The agent of the person's own that a session runs on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionCustomAgent {
    /// As in `listCustomAgents`. An agent that is not there any more was revoked: its sessions stay readable, and take
    /// no message.
    pub id: String,
    /// Absent: the server cannot read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewCustomAgentArgs {
    /// The `id` of a session's request with the kind `customAgent`.
    pub request: String,
}

/// A proposal as it is now. Show all of it before the person decides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewCustomAgentAnswer {
    /// `approveCustomAgent` takes it, and approves exactly what this answer shows. A later review replaces it. Absent:
    /// the person can only decline, and `problem` says why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    pub proposed: ProposedAgent,
    /// What the person must know of an agent of their own. Show it with the review.
    pub warning: String,
}

/// The agent that a session's agent proposes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProposedAgent {
    pub name: String,
    /// The command as the proposal has it. Absent with a `problem`: `profile` still has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The file that runs, with every link followed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// Each argument, as the program gets it. No shell reads them.
    pub args: Vec<String>,
    /// Where it runs.
    pub folder: CustomAgentFolder,
    /// The names of the environment variables that it asks for. Never a value.
    pub environment: Vec<String>,
    /// The groups of Nexus tools that it gets, such as `memory`.
    pub tools: Vec<String>,
    /// The whole proposal, as the agent wrote it.
    pub profile: String,
}

open_enum! {
    /// Where a custom agent runs.
    pub enum CustomAgentFolder {
        /// The folder of the project that its session starts in.
        Project = "project",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApproveCustomAgentArgs {
    /// The `review` that the person saw.
    pub review: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApproveCustomAgentAnswer {
    /// The approved agent's `id`.
    pub agent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeclineCustomAgentArgs {
    /// The request's `id`.
    pub request: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RevokeCustomAgentArgs {
    /// The agent's `id`.
    pub agent: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StartCustomAgentArgs {
    /// The agent's `id`.
    pub agent: String,
    pub project: String,
    /// The first message.
    pub text: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartCustomAgentAnswer {
    pub session: String,
}
