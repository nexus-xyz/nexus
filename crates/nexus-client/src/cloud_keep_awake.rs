//! Gateway's keep-awake routes for cloud machines: the person's own settings in the current organization, and the
//! fields of a machine that say when it sleeps and why it slept.
//!
//! Each path is named once here. The caller sends the call with its own transport. Answers read leniently: a field
//! that is missing or has the wrong type takes its default, so an older or newer Gateway never fails the read.
//!
//! A Gateway without the route answers 404, or 405 where a wider route takes the path
//! ([`crate::Error::is_not_offered`]). The app then shows only what works without it.

use serde_json::{Map, Value, json};

use crate::url::enc;

/// `GET`: the signed-in member's settings ([`Settings`]). `PUT`: change some of them ([`Change::body`]); an absent field
/// keeps its value, `keeps` merges per key, and `sleepAfterMinutes: null` goes back to the organization's default.
/// Out of range: 400 `invalid_keep_awake`.
pub const SETTINGS: &str = "/v1/cloud/keep-awake";
/// `GET`: the person's cloud machines (`{"machines": [...]}`), each read with [`Machine::of`].
pub const MACHINES: &str = "/v1/cloud/machines";

/// `POST`: put machine `id` to sleep now.
pub fn sleep(id: &str) -> String {
    format!("{MACHINES}/{}/sleep", enc(id))
}

/// `POST`: wake machine `id`.
pub fn wake(id: &str) -> String {
    format!("{MACHINES}/{}/wake", enc(id))
}

/// `GET`: one machine, read with [`Machine::of`].
pub fn machine(id: &str) -> String {
    format!("{MACHINES}/{}", enc(id))
}

/// The error code of a value out of range.
pub const INVALID: &str = "invalid_keep_awake";

/// One kind of work that may keep a machine awake, with its switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Keep {
    Commands,
    Previews,
    Browser,
    Mcp,
    Subagents,
    AgentRequests,
}

impl Keep {
    pub const ALL: [Keep; 6] = [
        Keep::Commands,
        Keep::Previews,
        Keep::Browser,
        Keep::Mcp,
        Keep::Subagents,
        Keep::AgentRequests,
    ];

    /// Its key in `keeps`.
    pub fn key(self) -> &'static str {
        match self {
            Keep::Commands => "commands",
            Keep::Previews => "previews",
            Keep::Browser => "browser",
            Keep::Mcp => "mcp",
            Keep::Subagents => "subagents",
            Keep::AgentRequests => "agentRequests",
        }
    }
}

/// The six switches. Each is on unless the answer says `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keeps([bool; 6]);

impl Default for Keeps {
    fn default() -> Self {
        Keeps([true; 6])
    }
}

impl Keeps {
    fn of(value: Option<&Value>) -> Keeps {
        let mut keeps = Keeps::default();
        for keep in Keep::ALL {
            if let Some(on) = value.and_then(|v| v.get(keep.key())).and_then(Value::as_bool) {
                keeps.set(keep, on);
            }
        }
        keeps
    }

    pub fn get(&self, keep: Keep) -> bool {
        self.0[keep as usize]
    }

    pub fn set(&mut self, keep: Keep, on: bool) {
        self.0[keep as usize] = on;
    }
}

/// The values a person sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Values {
    /// None: the organization's `cloudIdleMinutes`.
    pub sleep_after_minutes: Option<u32>,
    /// 0 is Off.
    pub answer_wait_minutes: u32,
    pub keeps: Keeps,
    pub task_hold_minutes: u32,
    pub machine_hold_minutes: u32,
}

impl Default for Values {
    /// The contract's defaults, for a field Gateway leaves out.
    fn default() -> Self {
        Values {
            sleep_after_minutes: None,
            answer_wait_minutes: 60,
            keeps: Keeps::default(),
            task_hold_minutes: 240,
            machine_hold_minutes: 720,
        }
    }
}

impl Values {
    fn of(value: &Value, fallback: Values) -> Values {
        Values {
            sleep_after_minutes: minutes(value, "sleepAfterMinutes"),
            answer_wait_minutes: minutes(value, "answerWaitMinutes").unwrap_or(fallback.answer_wait_minutes),
            keeps: Keeps::of(value.get("keeps")),
            task_hold_minutes: minutes(value, "taskHoldMinutes").unwrap_or(fallback.task_hold_minutes),
            machine_hold_minutes: minutes(value, "machineHoldMinutes").unwrap_or(fallback.machine_hold_minutes),
        }
    }
}

/// The highest values Gateway takes now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub sleep_after_max_minutes: u32,
    pub machine_hold_max_minutes: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            sleep_after_max_minutes: 240,
            machine_hold_max_minutes: 1440,
        }
    }
}

/// `GET /v1/cloud/keep-awake`: the person's values, the defaults, and the limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    pub values: Values,
    /// `defaults.sleepAfterMinutes` is the organization's own, so it is set even when the person chose none.
    pub defaults: Values,
    pub limits: Limits,
}

impl Settings {
    pub fn of(answer: &Value) -> Settings {
        let defaults = answer
            .get("defaults")
            .map(|d| Values::of(d, Values::default()))
            .unwrap_or_default();
        let limits = answer.get("limits");
        let fallback = Limits::default();
        Settings {
            values: Values::of(answer, defaults),
            defaults,
            limits: Limits {
                sleep_after_max_minutes: limits
                    .and_then(|l| minutes(l, "sleepAfterMaxMinutes"))
                    .unwrap_or(fallback.sleep_after_max_minutes),
                machine_hold_max_minutes: limits
                    .and_then(|l| minutes(l, "machineHoldMaxMinutes"))
                    .unwrap_or(fallback.machine_hold_max_minutes),
            },
        }
    }

    /// The settings once `change` is saved, so a page shows it before Gateway answers.
    pub fn with(mut self, change: Change) -> Settings {
        let values = &mut self.values;
        match change {
            Change::SleepAfter(minutes) => values.sleep_after_minutes = minutes,
            Change::AnswerWait(minutes) => values.answer_wait_minutes = minutes,
            Change::Keep(keep, on) => values.keeps.set(keep, on),
            Change::TaskHold(minutes) => values.task_hold_minutes = minutes,
            Change::MachineHold(minutes) => values.machine_hold_minutes = minutes,
        }
        self
    }
}

/// One change to the settings, as one `PUT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// None: back to the organization's default.
    SleepAfter(Option<u32>),
    AnswerWait(u32),
    Keep(Keep, bool),
    TaskHold(u32),
    MachineHold(u32),
}

impl Change {
    /// The `PUT` body: only the field that changes.
    pub fn body(self) -> Value {
        match self {
            Change::SleepAfter(minutes) => json!({ "sleepAfterMinutes": minutes }),
            Change::AnswerWait(minutes) => json!({ "answerWaitMinutes": minutes }),
            Change::Keep(keep, on) => {
                let mut keeps = Map::new();
                keeps.insert(keep.key().into(), Value::Bool(on));
                json!({ "keeps": keeps })
            }
            Change::TaskHold(minutes) => json!({ "taskHoldMinutes": minutes }),
            Change::MachineHold(minutes) => json!({ "machineHoldMinutes": minutes }),
        }
    }
}

/// Why an item of the machine's work did not keep it awake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Its switch is off.
    Off,
    /// It passed a longest-hold limit.
    Limit,
}

/// Work that ran when Gateway put the machine to sleep as idle, and did not count (`sleptWhile`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slept {
    /// `turn`, `question`, `command`, `preview`, `browser`, `mcp`, `subagent`, `agentRequest` or `sessionHold`.
    pub kind: String,
    pub label: String,
    pub why: Option<Why>,
}

/// What the keep-awake views read of a machine in Gateway's `MachineView`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Machine {
    pub id: String,
    pub name: Option<String>,
    /// Its session's title.
    pub title: Option<String>,
    /// `queued`, `creating`, `ready`, `sleeping`, `stopping`…
    pub state: String,
    /// When Gateway puts it to sleep if nothing holds it (RFC 3339 or unix ms, as Gateway sent it).
    pub sleep_at: Option<String>,
    pub sleeping_since: Option<String>,
    /// `budget`, `max_run`, `not_enabled`, `idle` or `resize`, while it is stopped.
    pub stop_reason: Option<String>,
    /// When Gateway wakes it for its next scheduled run.
    pub next_run_at: Option<String>,
    /// What ran when it slept as idle. Empty when nothing did, or when this Gateway does not say.
    pub slept_while: Vec<Slept>,
}

impl Machine {
    /// None without an id.
    pub fn of(value: &Value) -> Option<Machine> {
        let id = text(value, "id").filter(|id| !id.is_empty())?;
        Some(Machine {
            id,
            name: text(value, "name").filter(|n| !n.trim().is_empty()),
            title: text(value, "title").filter(|t| !t.trim().is_empty()),
            state: text(value, "state").unwrap_or_default(),
            sleep_at: stamp(value, "sleepAt"),
            sleeping_since: stamp(value, "sleepingSince"),
            stop_reason: text(value, "stopReason").filter(|r| !r.is_empty()),
            next_run_at: stamp(value, "nextRunAt"),
            slept_while: value
                .get("sleptWhile")
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(slept).collect())
                .unwrap_or_default(),
        })
    }

    /// The machines of a `GET /v1/cloud/machines` answer: a bare list or `{"machines": [...]}`.
    pub fn list(answer: &Value) -> Vec<Machine> {
        answer
            .get("machines")
            .unwrap_or(answer)
            .as_array()
            .map(|items| items.iter().filter_map(Machine::of).collect())
            .unwrap_or_default()
    }

    /// Asleep: its disk is kept and nothing runs.
    pub fn asleep(&self) -> bool {
        self.state == "sleeping"
    }

    /// Awake: its host runs.
    pub fn awake(&self) -> bool {
        self.state == "ready"
    }

    /// Gateway put it to sleep as idle while work that did not count ran.
    pub fn slept_during_work(&self) -> bool {
        self.asleep() && self.stop_reason.as_deref() == Some("idle") && !self.slept_while.is_empty()
    }
}

fn slept(value: &Value) -> Option<Slept> {
    Some(Slept {
        kind: text(value, "kind")?,
        label: text(value, "label").unwrap_or_default(),
        why: match value.get("why").and_then(Value::as_str) {
            Some("off") => Some(Why::Off),
            Some("limit") => Some(Why::Limit),
            _ => None,
        },
    })
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

/// A time as text: a string as it is, a number as its digits.
fn stamp(value: &Value, key: &str) -> Option<String> {
    match value.get(key)? {
        Value::String(text) if !text.trim().is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn minutes(value: &Value, key: &str) -> Option<u32> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

#[cfg(test)]
#[path = "cloud_keep_awake_tests.rs"]
mod tests;
