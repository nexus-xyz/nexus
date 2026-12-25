//! What an update of the engine waits for, under the `engineUpdate` feature. An app that brings a newer engine replaces
//! the one that runs only when nothing holds it. It can tell the person what does.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::Time;

/// `engineUpdateChanged`: all that an update waits for now. Replace what you have. Empty: nothing holds an update.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineUpdateChanged {
    pub waits_for: Vec<UpdateHold>,
}

/// Work that ends with the engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UpdateHold {
    pub kind: UpdateHoldKind,
    /// The session it belongs to. Absent: it belongs to none, or this app cannot see that session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// A command's text, what a subagent does, or the name of the agent that is installed. Absent: the session's own name says enough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The agent's task that this is: `changeTask` with `stop` ends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// The terminal it runs in: `closeTerminal` ends it. For a `question`, the command that waits: `changeTerminal` runs
    /// or declines it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
    /// Absent: nobody saw it start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Time>,
}

open_enum! {
    /// What kind of work it is.
    pub enum UpdateHoldKind {
        /// An agent works, or a message waits for it.
        Turn = "turn",
        /// The person has something to answer: a question, a permission, or a command that an agent wants to run.
        Question = "question",
        /// A command that an agent runs apart from its turn.
        Command = "command",
        /// A program in one of the person's terminals. An idle shell holds nothing.
        Terminal = "terminal",
        /// A subagent works.
        Subagent = "subagent",
        /// An agent set a time to go on.
        WakeUp = "wakeUp",
        /// An agent waits for a tool.
        Tool = "tool",
        /// The computer sets a project up.
        Setup = "setup",
        /// An agent of this computer is installed or updated.
        AgentInstall = "agentInstall",
    }
}
