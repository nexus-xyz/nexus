//! Settings › Keep awake, below the master switch (`Settings::keep_awake`): which activities hold this computer awake,
//! how long one piece of work may hold it, and whether the display stays on. The app's keep-awake worker applies it
//! (`apps/desktop/src/keep_awake.rs`).

use nexus_workbench::awake::Activity;
use serde::{Deserialize, Serialize};

/// The limit choices the page offers, in minutes; 0 is no limit. The file takes any number of minutes.
pub const LIMIT_CHOICES: [u32; 6] = [30, 60, 120, 240, 480, 0];

/// `settings.json`'s `keepAwakeOptions`. A field missing from the file takes its default; a block that does not read
/// is no block ([`crate::settings::Settings::keep_awake_options`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KeepAwake {
    /// Keep the display on too. Off: the screen may dim and lock, and the computer stays awake.
    pub display: bool,
    /// Turns, their start, and questions waiting on the person.
    pub turns: bool,
    /// Commands left running past a turn, by the agent or in the shared terminal.
    pub commands: bool,
    /// Wake-ups the agents set.
    pub wakeups: bool,
    /// Sub-agents still running past their parent's turn, and owed turns.
    pub subagents: bool,
    /// Sessions waiting on sessions they started.
    pub linked: bool,
    /// Work on remote hosts and cloud machines.
    pub remote: bool,
    /// The longest one command or background task may hold the computer, in minutes; 0: no limit.
    pub task_minutes: u32,
    /// The longest one session may hold the computer across its activities, in minutes; 0: no limit.
    pub session_minutes: u32,
    /// The longest all work together may hold the computer without a break, in minutes; 0: no limit.
    pub total_minutes: u32,
}

impl Default for KeepAwake {
    fn default() -> Self {
        KeepAwake {
            display: true,
            turns: true,
            commands: true,
            wakeups: true,
            subagents: true,
            linked: true,
            remote: true,
            task_minutes: 120,
            session_minutes: 480,
            total_minutes: 0,
        }
    }
}

impl KeepAwake {
    /// Whether this kind of work holds the computer awake.
    pub fn counts(&self, activity: Activity) -> bool {
        match activity {
            Activity::Turn => self.turns,
            Activity::Command => self.commands,
            Activity::Wakeup => self.wakeups,
            Activity::Subagent => self.subagents,
            Activity::Linked => self.linked,
        }
    }

    pub fn set_counts(&mut self, activity: Activity, on: bool) {
        match activity {
            Activity::Turn => self.turns = on,
            Activity::Command => self.commands = on,
            Activity::Wakeup => self.wakeups = on,
            Activity::Subagent => self.subagents = on,
            Activity::Linked => self.linked = on,
        }
    }
}

/// One session's own choice, from its menu (`settings.json`'s `keepAwakeSessions`, by session id). A session that has
/// none follows the activity scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionAwake {
    /// Every activity of this session holds, even kinds that are off in the scope. General rules and limits still apply.
    Always,
    /// This session never holds the computer awake.
    Never,
}

/// A limit in minutes for the person: "30 minutes", "2 hours", "No limit".
pub fn limit_label(minutes: u32) -> String {
    match minutes {
        0 => "No limit".into(),
        1 => "1 minute".into(),
        60 => "1 hour".into(),
        m if m % 60 == 0 => format!("{} hours", m / 60),
        m => format!("{m} minutes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_block_or_field_takes_its_default_and_counts_follow_the_switches() {
        let options: KeepAwake =
            serde_json::from_str(r#"{"wakeups": false, "taskMinutes": 30}"#).expect("keep-awake read");
        assert!(!options.counts(Activity::Wakeup));
        assert!(options.counts(Activity::Command));
        assert_eq!((options.task_minutes, options.session_minutes), (30, 480));
        let mut options = KeepAwake::default();
        options.set_counts(Activity::Linked, false);
        assert!(!options.linked);
    }

    #[test]
    fn a_session_choice_reads_by_name() {
        let sessions: std::collections::BTreeMap<String, SessionAwake> =
            serde_json::from_str(r#"{"t_1": "always", "t_2": "never"}"#).expect("session choices read");
        assert_eq!(sessions["t_1"], SessionAwake::Always);
        assert_eq!(sessions["t_2"], SessionAwake::Never);
    }

    #[test]
    fn limits_read_in_minutes_or_hours() {
        assert_eq!(limit_label(0), "No limit");
        assert_eq!(limit_label(30), "30 minutes");
        assert_eq!(limit_label(60), "1 hour");
        assert_eq!(limit_label(120), "2 hours");
        assert_eq!(limit_label(90), "90 minutes");
    }
}
