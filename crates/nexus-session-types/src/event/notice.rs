//! What a `Notice` row means to Nexus, apart from its words: its [`NoticeKind`]. Code decides by the kind and never by
//! the text, so a notice can be reworded and nothing else changes. The code that writes a notice gives it its kind
//! ([`NoticeKind::notice`]); readers ask [`WbEvent::notice_kind`].
//!
//! A row logged before kinds existed has none. [`legacy`] reads its kind from the words such rows had, kept there as
//! they were. It is the one place that reads a notice's words: a notice logged now carries its kind, so its words
//! never reach it.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

use super::{SessionAgent, Wake, WbEvent};

pub mod app_action;
pub mod legacy;

pub use app_action::{AppActionNotice, AppActionTarget};

#[cfg(test)]
mod tests;

/// What a `Notice` row means. A notice with none only says something to the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NoticeKind {
    /// A stop of the host cut the session's turn. A restart may resume it (`restart_resume`).
    Cut { by: Cut },
    /// Nexus resumed the session's turn by itself, after a restart or a crash (`restart_resume`).
    Resumed { after: Resumed },
    /// The person restarted the agent: its next message starts a new process.
    AgentRestarted,
    /// The account the agent ran on was signed out. Nothing resumes the turn but the person.
    SignedOut,
    /// The Nexus agent starts without the model context from its earlier run.
    AgentContextReset,
    /// The agent stopped between turns, and what it left running in the background stopped with it.
    BackgroundEnded,
    /// Desktop runs Claude Code under its own sandbox on macOS.
    ClaudeSandboxDisabled,
    /// The session moved into a new worktree (`moving`): its agent is told at its next start.
    Moved,
    /// Nexus interrupted an automatic turn at the crew's spend cap (`linked::spend`).
    SpendStop,
    /// The agent compacted its conversation to fit its context window.
    Compacted,
    /// An event that Gateway's history did not keep: its place. Only a reader of that history writes it.
    Omitted,
    /// A watched command ended (`terminal::watch`).
    Watch(WatchNotice),
    /// A watched command printed nothing for a while, so it may be hung (`terminal::watch::silence`).
    Silent(SilentNotice),
    /// What became of a wake-up that an update of Nexus outlived (`wake::kept`).
    Wakeup(WakeupNotice),
    /// An agent changed the app through an app action, or undid such a change (`app_actions::undo`).
    AppAction(AppActionNotice),
    /// The session's start waits until the person signs its agent in. It opens the prompt `request_id`, which an
    /// `ApprovalResolved` with that id closes. It names the agent and nothing else: no account, code or link.
    SignInWait { request_id: String, agent: SessionAgent },
}

/// Whom a `Notice` row is for, when it is not the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeAudience {
    /// Someone who looks into how Nexus works. A person can do nothing about it, so an app may leave it out.
    Developer,
}

/// Which stop cut a turn ([`NoticeKind::Cut`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cut {
    /// The host died mid-turn, and its next start found the turn open (`recover`).
    Closed,
    /// The app quit.
    Quit,
    /// The machine shut down under the host: it slept, rebooted or updated.
    MachineStop,
}

/// What a turn resumed after ([`NoticeKind::Resumed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Resumed {
    /// Nexus started again after the app quit or the host died.
    Restart,
    /// The machine started again after it shut down.
    MachineRestart,
    /// The agent crashed.
    Crash,
}

/// A watched command's end, as its notice says it ([`NoticeKind::Watch`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchNotice {
    /// The command's execution id.
    pub id: String,
    /// The name the agent saw (`terminal::watch::notice_name`); empty when it had none.
    pub name: String,
    pub end: WatchEnd,
    /// False for a row that says the agent was not told.
    pub delivered: bool,
}

/// How a watched command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WatchEnd {
    /// It exited with this code.
    Exited(u32),
    /// The person stopped it, or the session's scope changed.
    Stopped,
    /// Its exit status could not be read.
    NoCode,
}

/// A silent watched command, as its notice says it ([`NoticeKind::Silent`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SilentNotice {
    /// The command's execution id.
    pub id: String,
    /// The name the agent saw (`terminal::watch::notice_name`); empty when it had none.
    pub name: String,
    /// How long it had printed nothing, in minutes.
    pub minutes: u64,
    /// Its last line of output, cleaned as its name is. None when it printed no line, or its output is private.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    /// False for a row that says the agent was not told.
    pub delivered: bool,
}

/// A wake-up the agent set, kept while a newer Nexus takes over ([`NoticeKind::Wakeup`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeupNotice {
    /// The session whose agent set it. A fork's log has its source's rows, and the wake-up is not the fork's.
    pub session: String,
    /// The tool call that set it: its input in the log says what the agent asked to be told.
    pub call: String,
    pub wake: Wake,
    pub step: WakeupStep,
}

/// How far a kept wake-up got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WakeupStep {
    /// Nexus stops for an update: the next one starts the agent at its time.
    Waits,
    /// Its time came: the next turn is the wake-up.
    Starts,
    /// It will not come, and the row says why.
    Ended,
}

impl NoticeKind {
    /// The `Notice` row of this kind that says `text`.
    pub fn notice(self, text: impl Into<String>) -> WbEvent {
        WbEvent::Notice {
            text: text.into(),
            kind: Some(self),
            audience: None,
        }
    }

    /// The agent's process ended with this notice, and did not crash: what it ran in the background ended with it.
    pub fn process_ended(&self) -> bool {
        matches!(
            self,
            NoticeKind::Cut { .. } | NoticeKind::AgentRestarted | NoticeKind::SignedOut | NoticeKind::BackgroundEnded
        )
    }

    /// Nexus resumed the turn by itself.
    pub fn resumed(&self) -> bool {
        matches!(self, NoticeKind::Resumed { .. })
    }
}

impl WbEvent {
    /// A `Notice` row with no kind: it only says `text` to the person.
    pub fn notice(text: impl Into<String>) -> WbEvent {
        WbEvent::Notice {
            text: text.into(),
            kind: None,
            audience: None,
        }
    }

    /// What a `Notice` row means: the kind it was logged with, or for a row logged before kinds, the kind its words had
    /// ([`legacy::kind`]). None for any other event, and for a notice that only says something.
    pub fn notice_kind(&self) -> Option<NoticeKind> {
        match self {
            WbEvent::Notice { kind: Some(kind), .. } => Some(kind.clone()),
            WbEvent::Notice { text, kind: None, .. } => legacy::kind(text),
            _ => None,
        }
    }

    /// Whom a `Notice` row is for: as it was logged, or for a row from before it was said, by its words. None: the
    /// person, or another event.
    pub fn notice_audience(&self) -> Option<NoticeAudience> {
        match self {
            WbEvent::Notice {
                audience: Some(audience),
                ..
            } => Some(*audience),
            WbEvent::Notice { text, .. } => legacy::audience(text),
            _ => None,
        }
    }
}

/// Reads a kind or an audience this build does not know as none, so a newer host's row still reads, with its words.
pub(super) fn known<'de, D: Deserializer<'de>, T: DeserializeOwned>(deserializer: D) -> Result<Option<T>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| serde_json::from_value(value).ok()))
}
