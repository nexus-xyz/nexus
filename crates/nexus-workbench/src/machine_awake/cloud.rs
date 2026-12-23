//! The person's keep-awake settings for their cloud machines, as Gateway sends them in the heartbeat's answer
//! (`keepAwake`). Gateway stores them per person and organization and enforces only `sleepAfterMinutes`. The host
//! enforces the rest: which kinds of work count ([`Keeps`]), how long one task may hold the machine
//! ([`CloudSettings::task_hold`]), how long the machine may be held with no word from the person
//! ([`CloudSettings::machine_hold`]), and how long a question waits for an answer.
//!
//! An older Gateway sends no `keepAwake`: the machine then counts every kind of work with no limit, and the answer
//! wait is the machine's own ([`super::Settings`]).

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::MAX_ANSWER_WAIT_MINUTES;

/// The shortest and longest time one command or background task may hold the machine, in minutes.
pub const TASK_HOLD_MINUTES: (u32, u32) = (15, 24 * 60);
/// The shortest and longest time the machine may be held with no word from the person, in minutes.
pub const MACHINE_HOLD_MINUTES: (u32, u32) = (60, 24 * 60);
/// The defaults for a field Gateway leaves out: 4 hours for a task, 12 hours for the machine.
pub const DEFAULT_TASK_HOLD_MINUTES: u32 = 4 * 60;
pub const DEFAULT_MACHINE_HOLD_MINUTES: u32 = 12 * 60;

/// Which kinds of work keep the machine awake. A running turn always does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Keeps {
    /// An agent's background commands, watched terminal commands and the person's busy shell.
    pub commands: bool,
    /// A server left running while a preview link to its port is open.
    pub previews: bool,
    /// An agent-driven browser tab on the machine, or a tab the person follows.
    pub browser: bool,
    /// An MCP tool call in flight.
    pub mcp: bool,
    /// Sub-agents, subsessions and wake-ups.
    pub subagents: bool,
    /// Holds from the agent's `keep_awake` tool.
    pub agent_requests: bool,
}

impl Default for Keeps {
    fn default() -> Keeps {
        Keeps {
            commands: true,
            previews: true,
            browser: true,
            mcp: true,
            subagents: true,
            agent_requests: true,
        }
    }
}

/// Gateway's `keepAwake`, as the host applies it. A field Gateway leaves out takes its default, and a value out of
/// range is moved into it ([`CloudSettings::bounded`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudSettings {
    /// Gateway's own: the host only reports it.
    pub sleep_after_minutes: u32,
    /// How long a question to the person counts as work: 0 to [`MAX_ANSWER_WAIT_MINUTES`].
    pub answer_wait_minutes: u32,
    pub keeps: Keeps,
    /// How long one command or background task holds the machine ([`TASK_HOLD_MINUTES`]).
    pub task_hold_minutes: u32,
    /// How long the machine is held with no word from the person ([`MACHINE_HOLD_MINUTES`]).
    pub machine_hold_minutes: u32,
}

impl Default for CloudSettings {
    fn default() -> CloudSettings {
        CloudSettings {
            sleep_after_minutes: 30,
            answer_wait_minutes: super::DEFAULT_ANSWER_WAIT_MINUTES,
            keeps: Keeps::default(),
            task_hold_minutes: DEFAULT_TASK_HOLD_MINUTES,
            machine_hold_minutes: DEFAULT_MACHINE_HOLD_MINUTES,
        }
    }
}

fn minutes(minutes: u32) -> Duration {
    Duration::from_secs(u64::from(minutes) * 60)
}

impl CloudSettings {
    /// The `keepAwake` of a heartbeat's answer. None when there is none (an older Gateway), it is null, or it is not an
    /// object.
    pub fn of_answer(answer: &serde_json::Value) -> Option<CloudSettings> {
        let value = answer.get("keepAwake").filter(|value| value.is_object())?;
        serde_json::from_value::<CloudSettings>(value.clone())
            .ok()
            .map(CloudSettings::bounded)
    }

    /// The same settings, each value moved into its range.
    pub fn bounded(self) -> CloudSettings {
        CloudSettings {
            answer_wait_minutes: self.answer_wait_minutes.min(MAX_ANSWER_WAIT_MINUTES),
            task_hold_minutes: self.task_hold_minutes.clamp(TASK_HOLD_MINUTES.0, TASK_HOLD_MINUTES.1),
            machine_hold_minutes: self
                .machine_hold_minutes
                .clamp(MACHINE_HOLD_MINUTES.0, MACHINE_HOLD_MINUTES.1),
            ..self
        }
    }

    pub fn task_hold(&self) -> Duration {
        minutes(self.task_hold_minutes)
    }

    pub fn machine_hold(&self) -> Duration {
        minutes(self.machine_hold_minutes)
    }
}
