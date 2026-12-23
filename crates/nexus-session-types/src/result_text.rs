//! The words of a linked session's result, shared by what writes a batch into a parent's log (`nexus-workbench`'s
//! `linked::results`) and what reads it back ([`crate::session_results`]): how the turn ended, and the marker a cut
//! message ends with.

use crate::event::TurnStatus;

/// The tool that reads a cut answer in pages.
pub const READ_SESSION_RESULT: &str = "read_session_result";
/// The most a result's last message takes in its frame, escaped; then it is cut with [`CUT_MARK`].
pub const MAX_MESSAGE: usize = 8 * 1024;
/// What follows a last message that was cut.
pub const CUT_MARK: &str = "\n[Cut here: the rest is in that session's log.]";

/// How a linked session's last turn ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultStatus {
    Completed,
    /// Interrupted, or stopped.
    Stopped,
    /// An error, a crash, or a start that failed before the agent ran.
    Failed,
    /// It ended a turn while a watched command held it, and no notice woke it again: it did not finish its work, and
    /// will do nothing more by itself.
    Stalled,
    /// A report it sent while a watched command or a background sub-agent still holds it: more is to come.
    Waiting,
}

impl ResultStatus {
    pub fn of(status: TurnStatus) -> ResultStatus {
        match status {
            TurnStatus::Completed => ResultStatus::Completed,
            TurnStatus::Interrupted => ResultStatus::Stopped,
            TurnStatus::Error => ResultStatus::Failed,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ResultStatus::Completed => "completed",
            ResultStatus::Stopped => "stopped",
            ResultStatus::Failed => "failed",
            ResultStatus::Stalled => "stalled",
            ResultStatus::Waiting => "waiting",
        }
    }
}

/// The original positive sequence of a child's TurnEnd.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "i64", into = "i64")]
pub struct ResultTurnEnd(i64);

impl TryFrom<i64> for ResultTurnEnd {
    type Error = &'static str;

    fn try_from(seq: i64) -> Result<Self, Self::Error> {
        if seq <= 0 {
            return Err("Use a positive child turn-end sequence.");
        }
        Ok(Self(seq))
    }
}

impl From<ResultTurnEnd> for i64 {
    fn from(seq: ResultTurnEnd) -> Self {
        seq.0
    }
}

/// Whether the parent can read the pages of a cut answer.
#[derive(Clone, Copy)]
pub enum ResultPageAccess {
    Unavailable,
    Granted,
    AwaitingLaunch,
}

/// The bytes `ch` takes once it is escaped.
pub fn escaped_len(ch: char) -> usize {
    match ch {
        '&' => 5,
        '<' | '>' => 4,
        '"' => 6,
        ch => ch.len_utf8(),
    }
}

/// What a cut message ends with, for the parent's access.
pub fn retrieval_marker(access: ResultPageAccess) -> String {
    let instruction = match access {
        ResultPageAccess::Unavailable => return CUT_MARK.to_owned(),
        ResultPageAccess::Granted => format!("use {READ_SESSION_RESULT}"),
        ResultPageAccess::AwaitingLaunch => format!("If {READ_SESSION_RESULT} is available, use it"),
    };
    format!("\n[Cut here: {instruction} with this result's session as session_id and seq as turn_end_seq.]")
}

/// A legacy cut marker is a hint. Only the reader can prove the matching preview was delivered.
pub fn preview_prefix(text: &str) -> Option<&str> {
    let bounded = |prefix: &str, marker: &str| {
        let len = prefix.chars().map(escaped_len).sum::<usize>() + marker.len();
        (MAX_MESSAGE.saturating_sub(5)..=MAX_MESSAGE).contains(&len)
    };
    [
        ResultPageAccess::Unavailable,
        ResultPageAccess::Granted,
        ResultPageAccess::AwaitingLaunch,
    ]
    .into_iter()
    .find_map(|access| {
        let marker = retrieval_marker(access);
        text.strip_suffix(&marker).filter(|prefix| bounded(prefix, &marker))
    })
}
