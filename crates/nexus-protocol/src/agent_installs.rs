//! Installing and updating the coding agents of the engine's computer, under the `agentInstalls` feature. The app names
//! the agent and never a command: the engine runs the one that the agent's maker gives.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::ErrorObject;
use crate::open_enum;

/// A newer version of an installed agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentUpdate {
    pub version: String,
    /// The shell command that updates it the way it was installed, for the person to copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Why the person runs `command` themself. Absent: `installAgent` can do it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_hand: Option<ByHand>,
}

open_enum! {
    /// Why the engine does not update an agent.
    pub enum ByHand {
        /// It changes files that need an administrator's password.
        NeedsPassword = "needsPassword",
        /// Another program installed the agent, such as Homebrew, and updates it.
        OtherInstaller = "otherInstaller",
    }
}

/// An install or an update of an agent: the one that runs, or the last one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentInstallRun {
    pub id: String,
    pub kind: InstallKind,
    pub state: InstallRunState,
    /// What the installer said last, for people. Only while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorObject>,
}

open_enum! {
    pub enum InstallKind {
        Install = "install",
        Update = "update",
    }
}

open_enum! {
    /// How an install or an update goes. Only `running` is not final.
    pub enum InstallRunState {
        Running = "running",
        /// The agent's `install` has the version that is there now.
        Done = "done",
        /// `error` says why.
        Failed = "failed",
        Cancelled = "cancelled",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InstallAgentArgs {
    /// As in a session's `agent`.
    pub agent: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InstallAgentAnswer {
    pub run: AgentInstallRun,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CancelAgentInstallArgs {
    /// The `id` of the run.
    pub run: String,
    pub idempotency_key: String,
}
