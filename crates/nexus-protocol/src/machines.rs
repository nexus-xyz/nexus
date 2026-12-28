//! A person's cloud machines, under the `machines` feature: whether each one runs, how its start goes, what keeps it
//! awake, and what the person can do about it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::hello::Feature;
use crate::open_enum;
use crate::rows::PlaceKind;
use crate::wire::Time;

/// `machinesChanged`: the person's machines, in the same way as `sessionsChanged`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MachinesChanged {
    #[serde(default)]
    pub reset: bool,
    #[serde(default)]
    pub more: bool,
    #[serde(default)]
    pub rows: Vec<Machine>,
    /// The ids of the machines that are gone.
    #[serde(default)]
    pub removed: Vec<String>,
}

/// A machine that sessions run on. A field that is absent does not apply, or the server does not know it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    /// As in a session's `where.machine`.
    pub id: String,
    pub name: String,
    /// `cloud`, or `server` for one that the person brought.
    pub kind: PlaceKind,
    pub state: MachineState,
    /// Nexus on the machine is connected to the server now.
    pub online: bool,
    /// The features of the server's hello that work for the sessions on it. A machine with an older Nexus can lack some.
    /// Absent: not known, so go by the hello.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features: Option<Vec<Feature>>,
    /// The session it was made for. Absent for a server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// A bot uses it. Show it as the bot's: the person sends it nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bot: bool,
    /// When a machine that waits for a place stops waiting. While `queued`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued_until: Option<Time>,
    /// When it goes to sleep if nothing more happens. Absent while something keeps it awake with no end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep_at: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleeping_since: Option<Time>,
    /// Why it sleeps. Absent when the person put it to sleep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep_reason: Option<SleepReason>,
    /// When its next scheduled run is due. It wakes for that by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at: Option<Time>,
    /// What keeps it awake, as it last said. While it sleeps: what still ran, but did not count, when it went to sleep.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub work: Vec<MachineWork>,
    /// The person asked to keep it awake. It is not in `work`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<MachineHold>,
    /// The steps of its session's start so far, in order. At most the last one runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub start: Vec<StartStep>,
    /// Why it did not start or wake, or why its session did not start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<MachineFailure>,
}

open_enum! {
    /// Where a machine is in its life.
    pub enum MachineState {
        /// It waits for a place.
        Queued = "queued",
        Starting = "starting",
        Ready = "ready",
        /// It goes to sleep, or ends.
        Stopping = "stopping",
        /// A message to its session wakes it, and so does `changeMachine`.
        Sleeping = "sleeping",
        Failed = "failed",
    }
}

open_enum! {
    pub enum SleepReason {
        /// Nothing ran that counts.
        Idle = "idle",
        /// The budget or the credit is used up.
        Budget = "budget",
        /// It ran for the longest time that a machine may.
        LongestRun = "longestRun",
        /// The organization may not run cloud machines now.
        NotEnabled = "notEnabled",
        /// It ran out of memory, and comes back larger.
        Resize = "resize",
    }
}

/// One thing that runs on a machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MachineWork {
    pub kind: MachineWorkKind,
    /// What it is, for people, such as the command.
    pub label: String,
    /// Why it does not keep the machine awake. Absent: it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored: Option<WorkIgnored>,
}

open_enum! {
    pub enum MachineWorkKind {
        /// A turn of an agent.
        Turn = "turn",
        /// A question that waits for the person.
        Question = "question",
        /// A command in the background.
        Command = "command",
        /// A web page that the machine serves.
        Preview = "preview",
        Browser = "browser",
        /// An MCP server.
        Mcp = "mcp",
        Subagent = "subagent",
        /// The agent asked to stay awake.
        AgentRequest = "agentRequest",
    }
}

open_enum! {
    pub enum WorkIgnored {
        /// The person turned this kind of work off in their settings.
        Off = "off",
        /// It ran for the longest time that it may keep a machine awake.
        Limit = "limit",
    }
}

/// Until when the person keeps a machine awake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MachineHold {
    /// Absent: until the session is archived.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Time>,
}

/// One step of a start, on the server's clock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StartStep {
    pub kind: StartStepKind,
    pub started_at: Time,
    /// Absent while it runs, and on the step that failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Time>,
}

open_enum! {
    /// Leave out a step that your app does not know.
    pub enum StartStepKind {
        /// The machine is made.
        Machine = "machine",
        /// It boots, and Nexus on it connects.
        Connect = "connect",
        /// The repositories are cloned.
        Code = "code",
        /// The project's setup script runs.
        Setup = "setup",
        /// The agent gets the first message.
        Agent = "agent",
    }
}

/// Why a machine or its session did not start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MachineFailure {
    /// The reason, for people.
    pub message: String,
    /// The same for a program, such as `out_of_capacity`. Show `message` for a code that you do not know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The step of the start that failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<StartStepKind>,
    /// Whether the same again can work with nothing changed. Absent: the server does not know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeMachineArgs {
    pub machine: String,
    pub change: MachineChange,
    pub idempotency_key: String,
}

/// What to do with a machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MachineChange {
    /// Starts one that sleeps. One that runs stays as it is.
    Wake,
    /// Puts it to sleep now, with what runs on it. Its files stay.
    Sleep,
    /// Keeps one that runs awake, also with nothing to do. It never ends an earlier hold sooner.
    Hold {
        /// From now. Absent: until the session is archived.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        minutes: Option<u32>,
    },
    /// Ends the person's hold. The machine sleeps when it has nothing to do.
    Release,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MachineAnswer {
    pub machine: Machine,
}
