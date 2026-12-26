//! What a session's agent asks the person for beside its prompts: to start another session, or to change the app.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::Time;

/// What a session's agent waits for the person to answer, and what it changed in the app that can still be undone.
/// Whoever may read the session may read it. Only the person's app may answer or undo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionRequests {
    pub session: String,
    /// The requests that wait, the oldest first.
    pub requests: Vec<SessionRequest>,
    /// The changes that `undoSessionAction` can take back, the oldest first.
    pub actions: Vec<SessionAction>,
}

/// One request to the person. `answerSessionRequest` answers it by its `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionRequest {
    pub id: String,
    pub kind: SessionRequestKind,
    /// With `startSession`: the session that the agent wants to start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<AskedStart>,
    /// With `runAction`: the action that the agent wants to run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<AskedAction>,
}

open_enum! {
    /// What a request asks. An app shows a kind that it does not know as a request that it cannot answer.
    pub enum SessionRequestKind {
        /// Start another session. Answer with `new`, `here` or `dismiss`.
        StartSession = "startSession",
        /// Run an app action. Answer with `approve` or `decline`.
        RunAction = "runAction",
        /// Approve an agent of the person's own. `reviewCustomAgent` shows it by the request's `id`, and
        /// `approveCustomAgent` or `declineCustomAgent` answers. `answerSessionRequest` does not.
        CustomAgent = "customAgent",
    }
}

/// The session that an agent wants to start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AskedStart {
    pub title: String,
    /// The new session's first message.
    pub prompt: String,
    pub agent: String,
    /// `null`: the agent's default model.
    pub model: Option<String>,
    /// What the new agent may do on its own, such as `plan`.
    pub mode: String,
    /// Who pays, by the id that a start takes as `provider`: `nexus` or `subscription:claude:own`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// The name of the project that it starts in.
    pub project: String,
    /// It starts in another project than the session that asks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cross_project: bool,
    /// Where it starts when `new` names no `place`. Absent: on this computer, and the answer may name no place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<StartPlace>,
    /// `new` may name `cloud`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cloud: bool,
    /// The answer may have `remember`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_remember: bool,
    /// The number of the pull request that the new session reviews.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 9_007_199_254_740_991u64))]
    pub review: Option<u64>,
}

/// The app action that an agent wants to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskedAction {
    /// The action's id, such as `session.delete`.
    pub action: String,
    /// What the app asks, such as "Delete “Fix the build”?".
    pub question: String,
    /// What the action does, in one line.
    pub detail: String,
    /// With `schedule.enable`: the schedule that `approve` turns on. Show all of it: it is what the person agrees to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<AskedSchedule>,
}

/// A schedule that an agent wants to turn on, as it would run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AskedSchedule {
    pub id: String,
    pub title: String,
    /// The message that each run starts with.
    pub prompt: String,
    pub agent: String,
    /// `null`: the agent's default model.
    pub model: Option<String>,
    pub mode: String,
    /// Who pays, by the id that a start takes as `provider`.
    pub provider: String,
    /// Each run works in a new git worktree.
    pub worktree: bool,
    /// The repository of that worktree, in a project that holds many.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub when: AskedTimes,
    /// The first run once it is on. Absent: no time starts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at: Option<Time>,
    /// That run in the time zone of the schedule, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run: Option<String>,
    pub max_runs_per_day: u32,
    /// A run that was missed starts later.
    pub catch_up: bool,
    /// A call to its web address starts it too.
    pub webhook: bool,
    pub overlap: AskedOverlap,
    /// A run stops after so many minutes. Absent: no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_minutes: Option<u32>,
}

/// When a schedule runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskedTimes {
    pub kind: AskedTimesKind,
    /// With `interval`: the minutes from one run to the next.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    /// With `weekly`: the days, from 0 for Sunday to 6 for Saturday.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub days: Vec<u32>,
    /// With `weekly`: the minute of the day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minute: Option<u32>,
}

open_enum! {
    /// How a schedule finds its times.
    pub enum AskedTimesKind {
        Interval = "interval",
        Weekly = "weekly",
        /// Only a person or its web address starts it.
        Manual = "manual",
    }
}

open_enum! {
    /// What a run does that is due while the run before it still works.
    pub enum AskedOverlap {
        Skip = "skip",
        /// It waits for the end of that run.
        Queue = "queue",
        /// It starts beside that run.
        Allow = "allow",
    }
}

/// A change that a session's agent made in the app and that can still be undone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionAction {
    /// `undoSessionAction` takes it.
    pub run: String,
    /// The action's id, such as `session.archive`.
    pub action: String,
    /// What the agent did, such as "archived 2 sessions".
    pub text: String,
    pub at: Time,
    /// The undo is gone after this time.
    pub until: Time,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerSessionRequestArgs {
    pub session: String,
    /// The request's `id`. Answered or closed since: `prompt_not_open`.
    pub request: String,
    pub answer: SessionRequestAnswer,
    pub idempotency_key: String,
}

/// The person's answer. The first three answer a request to start a session, the last two a request to run an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SessionRequestAnswer {
    /// Start it in a session of its own.
    New {
        /// Where: `computer` or `cloud`. Absent: the place that the request names.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<StartPlace>,
        /// Do the same for each later request in this project.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remember: bool,
        /// With `remember`: where those start.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        later: Option<StartPlace>,
    },
    /// The agent does it itself, in its own session.
    Here {
        /// Do the same for each later request in this project.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remember: bool,
    },
    /// Neither. The agent hears that the person closed the request.
    Dismiss,
    /// Run the action.
    Approve,
    /// Do not run it.
    Decline,
}

open_enum! {
    /// Where a session starts that an agent asked for.
    pub enum StartPlace {
        /// On this computer.
        Computer = "computer",
        Cloud = "cloud",
        /// Where the agent asks each time.
        Agent = "agent",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UndoSessionActionArgs {
    /// The session whose agent ran the action.
    pub session: String,
    /// The run's id.
    pub run: String,
    pub idempotency_key: String,
}
