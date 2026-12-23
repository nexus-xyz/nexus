//! What keeps a cloud machine awake past its agents' own work: a hold that the person or an agent asks for, and how
//! long a question to the person counts as work. The machine's host reads both for its heartbeat, and Gateway sleeps
//! the machine no sooner than the hold's end.
//!
//! - **A hold.** "Keep awake for an hour" from the person's app, or the `keep_awake` tool from an agent. A hold lasts
//!   at most [`MAX_HOLD`] from when it is asked. A new hold never ends an older one sooner: the later end wins. The
//!   person ends a hold with "Let it sleep" ([`MachineAwake::release`]).
//! - **Waiting for an answer.** A turn that waits for the person's answer (a permission prompt) counts as work for
//!   [`Settings::answer_wait`]: 60 minutes unless the person chose another time, 0 for none. After it, the machine
//!   sleeps as idle, and the agent's question waits in its session.
//!
//! - **A session hold.** "Until I archive the session" from the person's app ([`SessionHold`]): the machine stays
//!   awake while the session is neither archived nor deleted, at most the machine limit from when it was set.
//! - **The person's settings from Gateway** ([`cloud`]). They come with each heartbeat's answer. When present, their
//!   answer wait replaces the machine's own, and they choose which work counts and how long it may hold the machine
//!   ([`running`]).
//!
//! The state lives in one JSON file in the host's folder, so a host restart or a machine wake keeps it.

mod cloud;
mod previews;
pub mod running;

pub use cloud::{
    CloudSettings, DEFAULT_MACHINE_HOLD_MINUTES, DEFAULT_TASK_HOLD_MINUTES, Keeps, MACHINE_HOLD_MINUTES,
    TASK_HOLD_MINUTES,
};

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The longest a hold lasts from when it is asked. Gateway caps each report's hold at the same time.
pub const MAX_HOLD: Duration = Duration::from_secs(8 * 60 * 60);

/// How long a question to the person counts as work when the person chose no time.
pub const DEFAULT_ANSWER_WAIT_MINUTES: u32 = 60;

/// The longest a question to the person may count as work.
pub const MAX_ANSWER_WAIT_MINUTES: u32 = 240;

/// The person's choices for their cloud machines, as the app hands them over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Minutes a question to the person counts as work; None: [`DEFAULT_ANSWER_WAIT_MINUTES`], 0: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_wait_minutes: Option<u32>,
}

impl Settings {
    /// Settings with `minutes`, refused past [`MAX_ANSWER_WAIT_MINUTES`].
    pub fn with_answer_wait(minutes: Option<u32>) -> Result<Settings, String> {
        match minutes {
            Some(minutes) if minutes > MAX_ANSWER_WAIT_MINUTES => Err(format!(
                "answerWaitMinutes is a whole number from 0 to {MAX_ANSWER_WAIT_MINUTES}, or null for {DEFAULT_ANSWER_WAIT_MINUTES}."
            )),
            minutes => Ok(Settings {
                answer_wait_minutes: minutes,
            }),
        }
    }

    /// How long a question to the person counts as work.
    pub fn answer_wait(&self) -> Duration {
        let minutes = self
            .answer_wait_minutes
            .unwrap_or(DEFAULT_ANSWER_WAIT_MINUTES)
            .min(MAX_ANSWER_WAIT_MINUTES);
        Duration::from_secs(u64::from(minutes) * 60)
    }

    /// Whether a question asked at `since` (epoch ms) still counts as work at `now`.
    pub fn answer_counts(&self, since: i64, now: i64) -> bool {
        now.saturating_sub(since) < duration_ms(self.answer_wait())
    }
}

/// Who asked for a hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HeldBy {
    Person,
    Agent,
}

/// A request to keep the machine awake until a time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hold {
    /// Epoch ms: when the hold ends.
    pub until: i64,
    pub by: HeldBy,
    /// Why, for the person: the agent's reason, or empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// The session whose agent asked; empty for the person.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub thread: String,
}

/// The person's hold on one session: "Until I archive the session". It keeps the machine awake while the session is
/// neither archived nor deleted, and at most the machine limit from when it was set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionHold {
    /// The session's id.
    pub session: String,
    /// Epoch ms: when the person set it.
    pub since: i64,
    /// Epoch ms: when it ends if the session is still open.
    pub ends_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    /// The person's session holds, one per session.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    session_holds: Vec<SessionHold>,
    #[serde(default)]
    settings: Settings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hold: Option<Hold>,
    /// Gateway's settings from the last heartbeat's answer. None: an older Gateway, or none heard yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    keep_awake: Option<CloudSettings>,
}

/// The machine's hold and settings, kept in one file.
#[derive(Debug)]
pub struct MachineAwake {
    path: PathBuf,
    state: Mutex<State>,
    /// The servers someone previews, with when each was last seen in use ([`previews`]).
    previews: previews::Previews,
}

fn duration_ms(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

impl MachineAwake {
    /// The state saved at `path`; a missing or unreadable file starts with none.
    pub fn load(path: &Path) -> MachineAwake {
        let state = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        MachineAwake {
            path: path.to_path_buf(),
            state: Mutex::new(state),
            previews: previews::Previews::default(),
        }
    }

    /// The claims of the `servers` left running that someone previews now ([`previews`]).
    pub(crate) fn preview_claims(&self, servers: &[crate::running_work::Serving]) -> Vec<crate::lease::Claim> {
        self.previews.claims(servers)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn save(&self, state: &State) -> Result<(), String> {
        let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(&temp, text)
            .and_then(|()| std::fs::rename(&temp, &self.path))
            .map_err(|e| format!("Could not save the keep-awake state to {}: {e}", self.path.display()))
    }

    pub fn settings(&self) -> Settings {
        self.state().settings
    }

    pub fn set_settings(&self, settings: Settings) -> Result<(), String> {
        let mut state = self.state();
        let mut next = state.clone();
        next.settings = settings;
        self.save(&next)?;
        *state = next;
        Ok(())
    }

    /// Gateway's settings, as the last heartbeat's answer gave them. None: an older Gateway.
    pub fn cloud_settings(&self) -> Option<CloudSettings> {
        self.state().keep_awake
    }

    /// Applies a heartbeat answer's settings (None: the answer had none). True when they changed: the next heartbeat
    /// then goes at once, so Gateway hears what they hold now.
    pub fn apply_cloud_settings(&self, settings: Option<CloudSettings>) -> Result<bool, String> {
        let mut state = self.state();
        if state.keep_awake == settings {
            return Ok(false);
        }
        let mut next = state.clone();
        next.keep_awake = settings;
        self.save(&next)?;
        *state = next;
        Ok(true)
    }

    /// The answer wait that applies: Gateway's when it sent one, else the machine's own.
    pub fn applied_settings(&self) -> Settings {
        let state = self.state();
        match state.keep_awake {
            Some(cloud) => Settings {
                answer_wait_minutes: Some(cloud.answer_wait_minutes),
            },
            None => state.settings,
        }
    }

    /// The hold that runs at `now`, if any.
    pub fn hold(&self, now: i64) -> Option<Hold> {
        self.state().hold.clone().filter(|hold| hold.until > now)
    }

    /// Asks to keep the machine awake for `duration` from `now`, at most [`MAX_HOLD`]. Answers the hold that runs
    /// after it: a hold that ends later stays as it is.
    pub fn keep_awake(
        &self,
        duration: Duration,
        by: HeldBy,
        reason: &str,
        thread: &str,
        now: i64,
    ) -> Result<Hold, String> {
        if duration.is_zero() {
            return Err("A hold lasts at least a minute.".into());
        }
        let until = now.saturating_add(duration_ms(duration.min(MAX_HOLD)));
        let mut state = self.state();
        if let Some(running) = state.hold.as_ref().filter(|hold| hold.until >= until) {
            return Ok(running.clone());
        }
        let hold = Hold {
            until,
            by,
            reason: reason.trim().to_string(),
            thread: thread.to_string(),
        };
        let mut next = state.clone();
        next.hold = Some(hold.clone());
        self.save(&next)?;
        *state = next;
        Ok(hold)
    }

    /// Holds the machine while `session` is open ("Until I archive the session"), at most the machine limit from `now`
    /// (Gateway's `machineHoldMinutes`, or its default). A new hold on the same session replaces the older one.
    pub fn hold_session(&self, session: &str, now: i64) -> Result<SessionHold, String> {
        let mut state = self.state();
        let minutes = state
            .keep_awake
            .map_or(DEFAULT_MACHINE_HOLD_MINUTES, |cloud| cloud.machine_hold_minutes);
        let hold = SessionHold {
            session: session.to_string(),
            since: now,
            ends_at: now.saturating_add(i64::from(minutes) * 60_000),
        };
        let mut next = state.clone();
        next.session_holds.retain(|held| held.session != session);
        next.session_holds.push(hold.clone());
        self.save(&next)?;
        *state = next;
        Ok(hold)
    }

    /// Ends the person's hold on `session`. True when there was one.
    pub fn release_session(&self, session: &str) -> Result<bool, String> {
        self.drop_session_holds(|held| held.session == session)
    }

    /// The session holds that have not run out at `now`, oldest first.
    pub fn session_holds(&self, now: i64) -> Vec<SessionHold> {
        self.state()
            .session_holds
            .iter()
            .filter(|held| held.ends_at > now)
            .cloned()
            .collect()
    }

    /// The claims of the session holds at `now` ([`crate::lease::Work::SessionHold`]): those whose session is still
    /// `open`. A hold that ran out, or whose session was archived or deleted, is dropped.
    pub(crate) fn session_claims(&self, now: i64, open: impl Fn(&str) -> bool) -> Vec<crate::lease::Claim> {
        let holds = self.state().session_holds.clone();
        let (kept, gone): (Vec<SessionHold>, Vec<SessionHold>) = holds
            .into_iter()
            .partition(|held| held.ends_at > now && open(&held.session));
        if !gone.is_empty()
            && let Err(error) = self.drop_session_holds(|held| gone.contains(held))
        {
            eprintln!("nexus-workbench: keep-awake: {error}");
        }
        kept.into_iter()
            .map(|held| {
                let mut claim =
                    crate::lease::Claim::new(&held.session, crate::lease::Work::SessionHold).until(held.ends_at);
                claim.since = Some(held.since);
                claim
            })
            .collect()
    }

    fn drop_session_holds(&self, drop: impl Fn(&SessionHold) -> bool) -> Result<bool, String> {
        let mut state = self.state();
        if !state.session_holds.iter().any(&drop) {
            return Ok(false);
        }
        let mut next = state.clone();
        next.session_holds.retain(|held| !drop(held));
        self.save(&next)?;
        *state = next;
        Ok(true)
    }

    /// Ends the hold now ("Let it sleep"). Answers the hold it ended, if one ran at `now`.
    pub fn release(&self, now: i64) -> Result<Option<Hold>, String> {
        let mut state = self.state();
        let ended = state.hold.clone().filter(|hold| hold.until > now);
        if state.hold.is_none() {
            return Ok(None);
        }
        let mut next = state.clone();
        next.hold = None;
        self.save(&next)?;
        *state = next;
        Ok(ended)
    }
}

impl crate::Workbench {
    /// Makes this workbench a cloud machine's: its host reads `awake` for each heartbeat.
    pub fn set_machine_awake(&self, awake: std::sync::Arc<MachineAwake>) {
        let mut config = self
            .inner
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        config.machine_awake = Some(awake);
    }

    /// The cloud machine's hold and settings; None off a cloud machine.
    pub fn machine_awake(&self) -> Option<std::sync::Arc<MachineAwake>> {
        self.config().machine_awake.clone()
    }

    /// Whether session `id` exists and is not archived: a session hold lasts while it is.
    pub fn session_open(&self, id: &str) -> bool {
        matches!(self.store().thread(id), Ok(Some(record)) if !record.summary.archived)
    }
}

#[cfg(test)]
#[path = "machine_awake_tests.rs"]
mod tests;
