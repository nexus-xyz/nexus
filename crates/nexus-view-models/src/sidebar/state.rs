//! A row's words: its state, and the session it was handed over from.

use nexus_protocol::rows::{HandoffFrom, SessionRow};
use nexus_session_types::attention::{Attention, Mark};

/// What a row says about its session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Attention(Attention),
    /// Its turn ended, and its agent waits on this many things. 0: the agent did not say on what.
    Background(u32),
    /// Its agent set a wake-up.
    Scheduled,
}

impl State {
    /// `mark` decides, so the words and the mark never disagree.
    pub(super) fn of(row: &SessionRow, attention: Option<Attention>, mark: Mark) -> Option<State> {
        match mark {
            Mark::Background | Mark::BackgroundUnread => {
                let waiting = row.background.as_ref().map_or(0, |background| background.waiting);
                Some(State::Background(waiting))
            }
            Mark::Scheduled | Mark::ScheduledUnread => Some(State::Scheduled),
            Mark::Running | Mark::You | Mark::Failed | Mark::Idle => attention.map(State::Attention),
        }
    }

    /// The words, with `{count}` where the number goes, so an app can translate them.
    pub fn label(self) -> &'static str {
        match self {
            State::Attention(attention) => attention.label(),
            State::Background(0) => "In background",
            State::Background(1) => "Waiting on 1 task",
            State::Background(_) => "Waiting on {count} tasks",
            State::Scheduled => "Scheduled",
        }
    }

    /// The words in English.
    pub fn text(self) -> String {
        match self {
            State::Background(waiting) => self.label().replace("{count}", &waiting.to_string()),
            State::Attention(_) | State::Scheduled => self.label().to_owned(),
        }
    }
}

pub(super) fn handoff_line(from: &HandoffFrom) -> String {
    // Each agent's short name, as Desktop writes it.
    let agent = match from.agent.as_str() {
        "claude" => "a Claude",
        "codex" => "a Codex",
        "nexus" => "a Nexus",
        "grok" => "a Grok",
        "opencode" => "an OpenCode",
        "antigravity" => "an Antigravity",
        _ => "another",
    };
    format!("from {agent} session")
}
