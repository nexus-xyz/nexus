//! Wake-ups that a dead host lost. A wake-up lives in its agent's process, and the run's end says when it will not come
//! ([`Workbench::wake_ended`](crate::Workbench)). A host that is killed, or a computer that loses power, writes no
//! such end. The next Nexus finds the wake-up's call in the session's log, with nothing after it that ended it, and
//! says there that it will not come.
//!
//! It says so once: the line it writes is itself such an end.

use super::{Call, LOST, Lost, Timing, fired, local_clock, lost_notice, parse};
use crate::event::{NoticeKind, StoredEvent, WbEvent};
use crate::{Result, Workbench, now_ms};

/// How many of a session's last rows a start reads. An agent sets its wake-up as it goes idle, so the call is near the
/// end.
const TAIL: i64 = 64;
/// A wake-up due longer ago than this is no news. It also bounds which sessions a start reads.
const NEWS: i64 = 7 * 24 * 60 * 60 * 1000;

/// When the wake-up was due that `events`, a session's last rows, leave open. None: the agent set none, or a later row
/// ended it. A fork's log starts with its source's rows, which are older than the fork (`created_at`), and their
/// wake-up is not the fork's.
fn left_open(events: &[StoredEvent], created_at: i64, timing: Timing) -> Option<i64> {
    let (last, call_id, call) = events
        .iter()
        .enumerate()
        .rev()
        .find_map(|(at, stored)| match &stored.event {
            WbEvent::Tool {
                id,
                name,
                input,
                parent: None,
            } => Some((at, id, parse(name, input, timing)?)),
            _ => None,
        })?;
    let Call::Set { delay_ms, .. } = call else {
        return None;
    };
    let set_at = events[last].at;
    let due = set_at + delay_ms;
    let over = events[last + 1..].iter().any(|stored| match &stored.event {
        WbEvent::ToolResult {
            id,
            is_error: true,
            parent: None,
            ..
        } => id == call_id,
        WbEvent::TurnStart { .. } => fired(due, stored.at),
        WbEvent::Notice { text, .. } => {
            text.starts_with(LOST) || matches!(stored.event.notice_kind(), Some(NoticeKind::Wakeup(_)))
        }
        _ => false,
    });
    (set_at >= created_at && !over).then_some(due)
}

/// Says in each session's log that the wake-up it had when the host died will not come. For a start of Nexus, before
/// any agent runs: a wake-up of a running agent is not lost.
pub(crate) fn report(wb: &Workbench) -> Result<()> {
    let since = now_ms() - NEWS;
    let sessions = wb.reader().with_db(|db| {
        let mut statement = db
            .prepare("select id, created_at from known_threads where agent = 'claude' and updated_at >= ?1")
            .map_err(crate::store::sql)?;
        let rows = statement
            .query_map([since], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
            .map_err(crate::store::sql)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(crate::store::sql)
    })?;
    let timing = wb.config().wake_timing;
    for (id, created_at) in sessions {
        let events = wb.reader().last_events(&id, TAIL)?;
        if let Some(due) = left_open(&events, created_at, timing).filter(|due| *due >= since) {
            let text = lost_notice(due, Lost::Ended(None), local_clock);
            wb.append(&id, WbEvent::notice(text))?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "crashed_tests.rs"]
mod tests;
