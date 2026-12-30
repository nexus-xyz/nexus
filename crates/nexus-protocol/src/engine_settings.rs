//! What the person set for the engine of their computer, under the `engineSettings` feature. Every Nexus app on that
//! computer shares these settings, and another app can change them at any time.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::requests::StartPlace;

/// The settings as they apply now: a setting that the person never changed has its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineSettings {
    pub subsessions: SubsessionSettings,
    pub worktrees: WorktreeSettings,
    pub hooks: HookSettings,
    /// The person lets the apps on this computer show conversations from other coding tools. An organization can lock
    /// this: the app that shows them applies the lock.
    pub local_history: bool,
    /// The person lets any program of theirs on this computer, such as the `nexus` CLI, list, start, message and stop
    /// the engine's sessions. Only the person's own apps change it.
    #[serde(default)]
    pub outside_access: bool,
}

/// The sessions that an agent starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SubsessionSettings {
    /// The agent of a new session can start others. A session that runs keeps what it has.
    pub on: bool,
    pub first_start: SubsessionStart,
    /// Where a subsession runs when its project says nothing else.
    pub runs_on: StartPlace,
    /// A subsession can run another agent than its parent.
    pub other_agents: bool,
    /// A subsession can run in another project.
    pub other_projects: bool,
    /// Each agent, and whether a session can start it.
    pub agents: BTreeMap<String, bool>,
    /// The times that watched commands can wake a session before the person writes again. Absent: no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_wakes: Option<u32>,
}

open_enum! {
    /// What happens when an agent wants to start a session.
    pub enum SubsessionStart {
        /// The person decides.
        Ask = "ask",
        /// It starts.
        New = "new",
        /// The agent does the work itself.
        Here = "here",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeSettings {
    /// Where the worktrees of new sessions go. Older worktrees stay where they are.
    pub folder: WorktreeFolder,
    /// The same, for a session that reviews a pull request.
    pub reviews: WorktreeFolder,
    /// What the names of new branches start with. It can be empty.
    pub branch_prefix: String,
    pub cleanup: WorktreeCleanup,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeFolder {
    pub path: String,
    /// The person chose it. False: it is the default.
    pub chosen: bool,
}

/// The worktrees that go away by themselves. One with work that is nowhere else always stays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeCleanup {
    /// After the session's pull request merged.
    pub merged: bool,
    /// After the session was archived.
    pub archived: bool,
    /// After this many days with no activity. Absent: never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_days: Option<u32>,
}

/// The commands that run on this computer when something happens in a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HookSettings {
    pub hooks: Vec<Hook>,
    /// The organization turned hooks off: none runs, and no app can change them.
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Hook {
    /// It changes with the hook's event or command.
    pub id: String,
    pub event: HookEvent,
    /// A shell command. It runs as the person.
    pub command: String,
    /// The engine ends a command that runs longer.
    pub timeout_secs: u32,
}

open_enum! {
    pub enum HookEvent {
        TurnFinished = "turnFinished",
        /// The agent asks something.
        NeedsYou = "needsYou",
        /// The session's pull request merged, and the session settled.
        Settled = "settled",
        Snoozed = "snoozed",
        Archived = "archived",
        /// A check on the session's pull request failed.
        CheckFailed = "checkFailed",
    }
}

/// Each absent field keeps what it has. The engine refuses the whole change or makes all of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEngineSettingsArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subsessions: Option<SubsessionsChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktrees: Option<WorktreesChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<HookChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_history: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside_access: Option<bool>,
    pub idempotency_key: String,
}

/// As in [`SubsessionSettings`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SubsessionsChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_start: Option<SubsessionStart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs_on: Option<StartPlace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_agents: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_projects: Option<bool>,
    /// Only the agents to change.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agents: BTreeMap<String, bool>,
    /// From 1 to 1000. 0: no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_wakes: Option<u32>,
}

/// As in [`WorktreeSettings`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorktreesChange {
    /// A full path. A blank one is the default folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// A full path. A blank one is the default folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviews: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleanup: Option<CleanupChange>,
}

/// As in [`WorktreeCleanup`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CleanupChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    /// From 1 to 365. 0: never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_days: Option<u32>,
}

/// A change of one hook. The other hooks stay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HookChange {
    Add {
        event: HookEvent,
        command: String,
        /// From 1 to 600. Absent: the default.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_secs: Option<u32>,
    },
    Replace {
        hook: String,
        event: HookEvent,
        command: String,
        /// From 1 to 600. Absent: the default.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_secs: Option<u32>,
    },
    Remove {
        hook: String,
    },
}
