//! What a list on the person's own computer shows of a session beyond its row: its branch and pull requests, who pays
//! and what it cost, and what waits in the sessions that it started. An app asks for it with `details`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::rows::Limited;
use crate::wire::Time;
use crate::workspace::DiffTotal;

fn none(count: &u32) -> bool {
    *count == 0
}

/// More facts about a session. A field that is absent, false or 0 does not apply.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionDetails {
    /// The id that its cloud machine itself gives it. Only in a list with `within`. `id` is its name in every call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_session: Option<String>,
    pub status: SessionStatus,
    /// Who pays, by the id that a start takes as `provider`: `nexus`, `subscription:claude:own` or a saved provider.
    pub provider: String,
    /// The person's other sign-in of the agent, when the session runs on one. Absent: the agent's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The person picked the organization's own key for this session, which started on their plan. The plan pays again from
    /// the first message after this time. Absent: `provider` is who pays until the person changes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_pays_from: Option<Time>,
    /// The person let Nexus's own agent go on with this session on credits. This agent goes on again at `planPaysFrom`,
    /// on the plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_agent: Option<String>,
    /// The person picked the paid credits of their plan for this session. They pay past the plan's limit until this time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_credits_until: Option<Time>,
    /// What it cost so far, as the agent reports it. On the person's plan, an estimate at API prices.
    pub cost_usd: f64,
    /// How full the agent's context is, and its size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 9_007_199_254_740_991u64))]
    pub context_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 9_007_199_254_740_991u64))]
    pub context_window: Option<u64>,
    /// Its own git worktree. Absent: it works in its project's folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<SessionWorktree>,
    /// The addresses of the pull requests it opened, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pull_requests: Vec<String>,
    /// The one of `pullRequests` to show: the latest that it opened or that the person linked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<String>,
    /// The pull request that it reviews.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewedPull>,
    /// Who started it, when it has a `parent`: `agent`, `person` or `crew`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    /// The session that it is a fork of. It may be deleted since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The same for the sessions that were started together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// It is in another project than its `parent`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cross_project: bool,
    /// Its agent may start sessions of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub orchestration: bool,
    /// It is too deep below other sessions for `orchestration`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub at_depth_limit: bool,
    /// Its agent's process runs, also between turns. False: the next message starts it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loaded: bool,
    /// The mode that its running agent started in. `mode` is the one in force.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_mode: Option<String>,
    /// Its agent's requests that wait on the person: to start a session, or to change the app.
    #[serde(default, skip_serializing_if = "none")]
    pub open_requests: u32,
    /// The sessions that its agent waits on, also while its turn runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waits_on: Vec<String>,
    /// The results of the sessions it started that its agent has not read.
    #[serde(default, skip_serializing_if = "none")]
    pub unread_results: u32,
    /// Why it runs no turn by itself: `person`, `parent` or `fault`. Absent: it may.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub halted: Option<String>,
    /// The sessions of its tree reached a limit, and run no turn by themselves until a person writes to the first one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    /// The limit was what the tree may spend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend_limit: Option<SpendLimit>,
    /// The chats beside it. They have no row of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub side_chats: Vec<SideChat>,
}

open_enum! {
    /// What a session does now, or how its last turn ended.
    pub enum SessionStatus {
        /// Its last turn ended well, or it had none.
        Idle = "idle",
        Starting = "starting",
        Running = "running",
        /// It waits on the person.
        Waiting = "waiting",
        /// Its last turn was stopped.
        Interrupted = "interrupted",
        /// Its last turn failed.
        Failed = "failed",
    }
}

/// The git worktree that a session works in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionWorktree {
    pub branch: String,
    /// What the branch started from, such as `origin/main`.
    pub base: String,
    /// It is off the disk. The session can be read, and runs no more. A `borrowed` one can come back, and then the session
    /// runs again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// Another app made the folder and its branch, so they stay when the session goes. `changeSessionWorktree` does not
    /// remove it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub borrowed: bool,
    /// What the branch changed against `base`, as the last turn left it. Only of a session with a `parent`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<DiffTotal>,
}

/// A pull request that a session reviews.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewedPull {
    #[schemars(range(max = 9_007_199_254_740_991u64))]
    pub number: u64,
    pub url: String,
}

/// What a tree of sessions may spend, and what it spent when that stopped it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpendLimit {
    pub cap_usd: f64,
    pub spent_usd: f64,
}

/// A chat beside a session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SideChat {
    pub id: String,
    /// The id that its cloud machine itself gives it, as in the details of a session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_session: Option<String>,
    pub status: SessionStatus,
    pub updated_at: Time,
    /// As on a row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attention_at: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limited: Option<Limited>,
}
