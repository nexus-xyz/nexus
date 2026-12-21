//! What a running `agy` conversation waits on, read from its database for phone control of `nexus agy`: the tool
//! calls that wait for the person's approval, and whether a turn runs.
//!
//! agy publishes no schema here either; these were read from conversations agy wrote. A tool result with `status` 9
//! waits for the person, and its metadata (5.4) names its call as a model reply does (id, tool, arguments). Each turn
//! ends with one row in `executor_metadata`, whose field 3 is the turn's last step. A prompt after that step opens the
//! next turn.

use std::path::Path;

use super::{Call, PROMPT, Status, TOOL_RESULT, bytes, fields, open, timestamp, tool_call};
use crate::protobuf::Malformed;

/// `status` of a step that waits for the person: a tool call's approval.
const WAITING: i64 = 9;

/// A tool call that waits for the person's approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// The tool result's step.
    pub idx: i64,
    pub call: Call,
}

/// The conversation as it stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Live {
    /// Tool calls that wait for the person, oldest first. agy asks about them in this order.
    pub waiting: Vec<Waiting>,
    /// A turn runs: a step is still being written or waits, or the newest prompt came after the last turn ended.
    pub running: bool,
    /// When agy wrote the newest prompt (5.1), in milliseconds since the epoch.
    pub prompted_at_ms: Option<i64>,
}

/// Reads the conversation database at `path`.
pub fn read(path: &Path) -> Result<Live, String> {
    let unreadable = |_| "the conversation file could not be read".to_string();
    let db = open(path).map_err(|_| "the conversation file could not be opened".to_string())?;
    let mut statement = db
        .prepare("SELECT idx, step_type, step_payload FROM steps WHERE status = ?1 ORDER BY idx")
        .map_err(unreadable)?;
    let rows = statement
        .query_map([WAITING], |row| {
            let payload = row.get_ref(2)?.as_blob().ok().map(<[u8]>::to_vec);
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, payload))
        })
        .map_err(unreadable)?;
    let mut waiting = Vec::new();
    for row in rows {
        let (idx, kind, payload) = row.map_err(unreadable)?;
        // A waiting step that is not a tool result, or whose call does not decode, is not shown: the person answers
        // it at the computer.
        if kind == TOOL_RESULT
            && let Some(call) = payload.and_then(|payload| asked_call(&payload).ok())
        {
            waiting.push(Waiting { idx, call });
        }
    }
    let unsettled: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM steps WHERE status NOT IN (?1, ?2, ?3)",
            [Status::DONE, Status::BACKGROUND, Status::FAILED],
            |row| row.get(0),
        )
        .map_err(unreadable)?;
    let prompt: Option<(i64, Option<Vec<u8>>)> = db
        .query_row(
            "SELECT idx, step_payload FROM steps WHERE step_type = ?1 ORDER BY idx DESC LIMIT 1",
            [PROMPT],
            |row| Ok((row.get(0)?, row.get_ref(1)?.as_blob().ok().map(<[u8]>::to_vec))),
        )
        .map(Some)
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            error => Err(error),
        })
        .map_err(unreadable)?;
    let ended = last_turn_end(&db).map_err(unreadable)?;
    let opened = prompt
        .as_ref()
        .is_some_and(|(idx, _)| ended.is_none_or(|end| *idx > end));
    Ok(Live {
        waiting,
        running: unsettled > 0 || opened,
        prompted_at_ms: prompt
            .and_then(|(_, payload)| payload)
            .and_then(|payload| written_at(&payload).ok().flatten()),
    })
}

/// The last step of the newest turn that ended (`executor_metadata` field 3). None: no turn ended yet.
fn last_turn_end(db: &rusqlite::Connection) -> rusqlite::Result<Option<i64>> {
    let data: Option<Vec<u8>> = db
        .query_row(
            "SELECT data FROM executor_metadata ORDER BY idx DESC LIMIT 1",
            [],
            |row| Ok(row.get_ref(0)?.as_blob().ok().map(<[u8]>::to_vec)),
        )
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            error => Err(error),
        })?;
    let Some(data) = data else {
        return Ok(None);
    };
    let mut last = None;
    // A row that does not decode is a turn whose end is not known: no turn reads as running because of it.
    let _ = fields(&data, |field, value| {
        if let (3, crate::protobuf::Wire::Varint(step)) = (field, value) {
            last = i64::try_from(step).ok();
        }
        Ok(())
    });
    Ok(last.or(Some(i64::MAX)))
}

/// The call a waiting tool result names in its metadata (5.4).
fn asked_call(payload: &[u8]) -> Result<Call, Malformed> {
    let mut call = None;
    fields(payload, |field, value| {
        if field == 5 {
            fields(bytes(value)?, |field, value| {
                if field == 4 {
                    call = Some(tool_call(bytes(value)?)?);
                }
                Ok(())
            })?;
        }
        Ok(())
    })?;
    call.ok_or(Malformed)
}

/// When a step was written (5.1).
fn written_at(payload: &[u8]) -> Result<Option<i64>, Malformed> {
    let mut at = None;
    fields(payload, |field, value| {
        if field == 5 {
            fields(bytes(value)?, |field, value| {
                if field == 1 {
                    at = Some(timestamp(bytes(value)?)?);
                }
                Ok(())
            })?;
        }
        Ok(())
    })?;
    Ok(at)
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
