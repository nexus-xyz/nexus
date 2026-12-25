//! What a project may run by itself on the engine's computer, under the `projectTrust` feature. A repository can carry
//! hooks, MCP servers and rules for the agents that work in it. The person trusts the repository once, and later says
//! about each new thing whether it may run.
//!
//! Only an app on the engine's own computer gets these operations. Gateway relays them for nobody.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetProjectTrustArgs {
    pub project: String,
    /// Looks in the folder of this session of the project, such as a worktree. Absent: in the project's own folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// The person's answer. The engine refuses all of it when one id is not in the folder any more: read it again then.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerProjectTrustArgs {
    pub project: String,
    /// As in `getProjectTrust`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// Whether the repository's own settings load at all. Absent: as it is. A yes allows nothing that runs by itself: send
    /// the ids that the person saw in `allow`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trusted: Option<bool>,
    /// The ids of the things that may run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow: Vec<String>,
    /// The ids of the things that stay off, and do not ask again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_off: Vec<String>,
    pub idempotency_key: String,
}

/// What a folder of the project runs by itself, and what the person said of it. An answer counts from the next start of
/// an agent. A yes is for this folder and its worktrees. A no and `keepOff` are for every copy of the repository on this
/// computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTrust {
    pub project: String,
    pub state: TrustState,
    /// Nobody was asked: Nexus made this clone itself, of a repository of the person's organization.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_organization: bool,
    /// How many skills, subagents and commands run nothing by themselves, but load only after a yes. Nexus passes the
    /// others before that. Only with `unanswered`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub text_waits: u32,
    /// What it runs by itself. Those that wait for an answer come first.
    pub things: Vec<TrustThing>,
    /// How many more there are than `things` has.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more: u32,
    /// The agents with things here that cannot leave out one of them. All of the project's settings for such an agent stay
    /// off until each of its things is allowed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub all_or_nothing: Vec<String>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

open_enum! {
    /// Whether the repository's own settings load.
    pub enum TrustState {
        /// The person has to say. Until then the agent reads none of the project's settings, and Nexus passes text only.
        Unanswered = "unanswered",
        /// They load, but for the things that are not allowed.
        Trusted = "trusted",
        /// The person said no.
        KeptOff = "keptOff",
        /// The session's branch is someone else's pull request. Its settings never load, and no answer changes that.
        OutsidePullRequest = "outsidePullRequest",
    }
}

/// One thing that runs by itself, or lets something run unasked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrustThing {
    /// Names exactly this content. It changes with one character of the command, or of a file that the command names.
    /// Absent when the engine cannot read it: it stays off, and no answer allows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub kind: TrustKind,
    /// What the person reads: the exact command, the rule, or the setting with its value. Text of the repository, so show
    /// it as plain text.
    pub text: String,
    /// The file it is in, from the folder.
    pub file: String,
    /// The agents that would run it.
    pub agents: Vec<String>,
    /// The answer. Absent: it is new, and off until the person allows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed: Option<bool>,
}

open_enum! {
    /// What kind of thing a project runs.
    pub enum TrustKind {
        /// A command that runs at a moment of the session.
        Hook = "hook",
        /// An MCP server, which starts with the session.
        Server = "server",
        /// A rule that lets a tool or command run unasked, or a freer start mode.
        Rule = "rule",
        /// Code that runs inside the agent.
        Plugin = "plugin",
        /// A skill, subagent or slash command that runs something as it loads, or lets something run unasked.
        Skill = "skill",
        /// Another setting: a variable, a command helper, or one that this engine does not know.
        Setting = "setting",
    }
}
