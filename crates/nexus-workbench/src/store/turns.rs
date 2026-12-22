//! What the log says about a session's turns and prompts, for [`crate::turn_results`] and [`crate::open_prompts`]. Each
//! read picks its events by kind in SQL, so a session with a long log does not decode all of it.

use rusqlite::{OptionalExtension, params};

use super::{Reader, read_events, sql};
use crate::Result;
use crate::event::StoredEvent;

/// One kind of event between two others (`?2 < seq < ?3`), oldest first. `?4` is a JSON list of kinds.
const OF_KINDS: &str = "select seq, at, body from events
                 where thread_id = ?1 and seq > ?2 and seq < ?3
                   and json_extract(body, '$.kind') in (select value from json_each(?4))
                 order by seq";
const TURN_START: &str = "select seq from events
                 where thread_id = ?1 and seq > ?2 and json_extract(body, '$.kind') = 'turnStart'
                   and json_extract(body, '$.turnId') = ?3
                 order by seq limit 1";
const PERSON_MESSAGES: &str = "select seq from events
                 where thread_id = ?1 and json_extract(body, '$.kind') = 'user' and json_extract(body, '$.from') is null
                 order by seq desc";

impl Reader {
    /// The session's events of `kinds` (their names on the wire) with `after < seq < before`, oldest first.
    pub(crate) fn events_of_kinds(
        &self,
        thread_id: &str,
        kinds: &[&str],
        after: i64,
        before: i64,
    ) -> Result<Vec<StoredEvent>> {
        let kinds = serde_json::to_string(kinds).map_err(sql)?;
        self.with(|db| {
            let mut statement = db.prepare_cached(OF_KINDS).map_err(sql)?;
            read_events(&mut statement, params![thread_id, after, before, kinds], thread_id)
        })
    }

    /// The seq of the first `TurnStart` of turn `turn_id` after `after`.
    pub(crate) fn turn_start(&self, thread_id: &str, turn_id: &str, after: i64) -> Result<Option<i64>> {
        self.with(|db| {
            db.prepare_cached(TURN_START)
                .map_err(sql)?
                .query_row(params![thread_id, after, turn_id], |row| row.get(0))
                .optional()
                .map_err(sql)
        })
    }

    /// The seqs of the messages the person sent the session, newest first.
    pub(crate) fn person_messages(&self, thread_id: &str) -> Result<Vec<i64>> {
        self.with(|db| {
            db.prepare_cached(PERSON_MESSAGES)
                .map_err(sql)?
                .query_map([thread_id], |row| row.get(0))
                .map_err(sql)?
                .collect::<std::result::Result<_, _>>()
                .map_err(sql)
        })
    }

    /// Whether message `seq` still waits for its agent (`queued_turns`).
    pub(crate) fn is_owed(&self, thread_id: &str, seq: i64) -> Result<bool> {
        self.with(|db| {
            db.prepare_cached("select exists (select 1 from queued_turns where thread_id = ?1 and seq = ?2)")
                .map_err(sql)?
                .query_row(params![thread_id, seq], |row| row.get(0))
                .map_err(sql)
        })
    }
}
