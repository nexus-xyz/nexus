//! Scheduled sessions of the engine's computer, under the `schedules` feature: a prompt on a project that starts a new
//! session at its times, when its webhook is called, or when the person runs it. A schedule runs only while the Nexus
//! app, or its background service, is open.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::{Time, Token};

/// A schedule, without its prompt: a prompt can be long, and `getSchedule` has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub project: String,
    /// Absent: the project is closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    pub title: String,
    pub agent: String,
    /// Absent: the agent's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Absent: the model's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    pub mode: String,
    pub provider: String,
    pub worktree: bool,
    /// In a project that is a folder of repositories: the one that each run's worktree comes from, by its folder's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// Absent: this version of the engine cannot read it. See `newer`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<ScheduleTimes>,
    pub enabled: bool,
    pub runs_per_day: u32,
    pub catch_up: bool,
    pub overlap: ScheduleOverlap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_minutes: Option<u32>,
    /// Absent: it is off, or it runs only when started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at: Option<Time>,
    /// The last runs, the newest first.
    pub runs: Vec<ScheduleRun>,
    /// Absent: its webhook is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook: Option<ScheduleWebhook>,
    pub created_at: Time,
    /// The session whose agent added it. Absent: the person did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    /// An agent added it, and it does not run before the person turns it on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waits_for_person: bool,
    /// A newer Nexus wrote it. This one can only turn it off or delete it, and some of its facts can be missing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub newer: bool,
    /// The bot that runs it now. It is off here, and stays in the list so the person can find that bot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_to_bot: Option<String>,
}

/// When a schedule runs. Its days and its clock are those of the engine's computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ScheduleTimes {
    /// Every so many minutes: 10 to 10080, which is one week.
    Interval { minutes: u32 },
    /// At one time on some days of the week.
    Weekly {
        /// `0` is Sunday and `6` is Saturday. At least one.
        days: Vec<u8>,
        /// Minutes after midnight: `540` is 09:00.
        minute: u16,
    },
    /// Only when the person or its webhook starts it.
    Manual,
}

open_enum! {
    /// What a timed run does while the run before it still works.
    pub enum ScheduleOverlap {
        /// It does not start.
        Skip = "skip",
        /// It starts when the run before it ends. One run waits at most.
        Queue = "queue",
        /// It starts beside it.
        Allow = "allow",
    }
}

/// One run, or one that did not start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleRun {
    pub at: Time,
    pub trigger: ScheduleTrigger,
    pub status: ScheduleRunStatus,
    /// The session it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// Why it was skipped or failed, for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

open_enum! {
    /// What started a run.
    pub enum ScheduleTrigger {
        Time = "time",
        Webhook = "webhook",
        /// `runSchedule`.
        Now = "now",
    }
}

open_enum! {
    pub enum ScheduleRunStatus {
        Started = "started",
        Skipped = "skipped",
        Failed = "failed",
    }
}

/// A webhook that is on. A `POST` to its address with `Authorization: Bearer <token>` starts a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleWebhook {
    /// An address on the engine's computer, which only a program there can call. Absent: the engine does not listen yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListSchedulesAnswer {
    /// The oldest first.
    pub schedules: Vec<Schedule>,
    /// The server has a sign-in and does not know yet whose it is, so schedules of that person can be missing. Only from a
    /// server with the `schedulesByPerson` feature.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub person_unknown: bool,
}

/// `schedulesChanged`: schedules in the same way as `sessionsChanged`, in one push.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SchedulesChanged {
    #[serde(default)]
    pub reset: bool,
    #[serde(default)]
    pub schedules: Vec<Schedule>,
    /// The ids of schedules that are gone.
    #[serde(default)]
    pub removed: Vec<String>,
    /// The server has a sign-in and does not know yet whose it is, so schedules of that person can be missing. Each push
    /// says it anew. Only from a server with the `schedulesByPerson` feature.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub person_unknown: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetScheduleArgs {
    pub schedule: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetScheduleAnswer {
    pub schedule: Schedule,
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleAnswer {
    pub schedule: Schedule,
}

/// `agent`, `model`, `effort`, `mode` and `provider` are as in `StartIntent`: the same rules fill in the agent, the mode
/// and the provider, and refuse what the caller may not use with `start_refused`. A provider saved on the computer is
/// refused too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddScheduleArgs {
    pub project: String,
    /// The first message of each run's session.
    pub prompt: String,
    pub when: ScheduleTimes,
    /// Absent or blank: the prompt's first line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Absent or `default`: the agent's own at each run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Absent or `default`: the model's own at each run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Each run in a new git worktree, where the project has a repository. Absent: yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<bool>,
    /// As in [`Schedule::repo`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// Absent: on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// The most runs in one day, 1 to 48. Absent: 12.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs_per_day: Option<u32>,
    /// Run once after a time that Nexus missed because it was closed. Absent: yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catch_up: Option<bool>,
    /// Absent: `skip`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlap: Option<ScheduleOverlap>,
    /// A run that still works after so many minutes is stopped, 1 to 1440. Absent or `0`: no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_minutes: Option<u32>,
    pub idempotency_key: String,
}

/// Each absent field keeps what it has. The engine refuses the whole change or makes all of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateScheduleArgs {
    pub schedule: String,
    /// `false` alone always works, also with a closed project and for a schedule that a newer Nexus wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<ScheduleTimes>,
    /// A blank one gives the prompt's first line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Another agent does not keep the model and the effort: those were for the agent before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// `default` gives the agent's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// `default` gives the model's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<bool>,
    /// A blank one takes it away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs_per_day: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catch_up: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlap: Option<ScheduleOverlap>,
    /// `0` takes the limit away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_minutes: Option<u32>,
    pub idempotency_key: String,
}

/// The arguments of `deleteSchedule` and `runSchedule`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleCommandArgs {
    pub schedule: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetScheduleWebhookArgs {
    pub schedule: String,
    /// `true` makes a new token each time, and the token before it stops working.
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetScheduleWebhookAnswer {
    /// Absent: the webhook is off now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook: Option<NewScheduleWebhook>,
}

/// A webhook with its token. Only this answer has the token, so show it to the person now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NewScheduleWebhook {
    pub url: String,
    pub token: Token,
}
