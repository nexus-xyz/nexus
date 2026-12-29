//! What a session's row says, in the words of the rules that Desktop's own sessions follow too.

use nexus_protocol::rows::{SessionRow, SessionState};
use nexus_protocol::wire::Time;
use nexus_session_types::event::{LimitStop, ThreadStatus};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

pub(crate) fn status(row: &SessionRow) -> ThreadStatus {
    if row.open_prompts > 0 {
        ThreadStatus::Approval
    } else if row.state == SessionState::Failed {
        ThreadStatus::Error
    } else if row.busy {
        ThreadStatus::Running
    } else if row.state == SessionState::Starting {
        ThreadStatus::Starting
    } else {
        ThreadStatus::Idle
    }
}

/// The usage limit that stopped the last turn.
pub(crate) fn limit(row: &SessionRow) -> Option<LimitStop> {
    row.limited.as_ref().map(|limited| LimitStop {
        resets_at: limited.resets_at.as_ref().and_then(parsed),
        scheduled: limited.scheduled,
        credits: limited.credits,
    })
}

/// A wire time in milliseconds since 1970. One that does not read counts as the oldest.
pub fn millis(time: &Time) -> i64 {
    parsed(time).unwrap_or(0)
}

fn parsed(time: &Time) -> Option<i64> {
    let time = OffsetDateTime::parse(&time.0, &Rfc3339).ok()?;
    Some((time.unix_timestamp_nanos() / 1_000_000) as i64)
}
