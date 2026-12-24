//! What the log says about a session's turns and prompts, for [`crate::turn_results`] and [`crate::open_prompts`]. Each
//! read picks its events by kind in SQL, so a session with a long log does not decode all of it.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use nexus_protocol::parts::{Kind, Mark};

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

const FROM: &str = "select seq, at, body from events where thread_id = ?1 and seq > ?2 order by seq limit ?3";
const TURN_MARK: &str = "select seq, at, body from events
                 where thread_id = ?1 and seq <= ?2 and json_extract(body, '$.kind') in ('turnStart', 'turnEnd')
                 order by seq desc limit 1";
const MARKS: &str = "select seq, json_extract(body, '$.kind'), length(cast(body as blob)) from events
                 where thread_id = ?1 and seq <= ?2 order by seq desc limit ?3";
const TURNS_BEFORE: &str = "select count(*) from events
                 where thread_id = ?1 and seq < ?2 and json_extract(body, '$.kind') = 'turnStart'";

impl Reader {
    /// At most `limit` of the session's events up to event `end`, newest first, as [`nexus_protocol::parts::start`]
    /// sees them.
    pub(crate) fn marks_before(&self, thread_id: &str, end: u64, limit: usize) -> Result<Vec<Mark>> {
        let (end, limit) = (whole(end), whole(limit as u64));
        self.with(|db| {
            db.prepare_cached(MARKS)
                .map_err(sql)?
                .query_map(params![thread_id, end, limit], |row| {
                    let kind: Option<String> = row.get(1)?;
                    Ok(Mark {
                        seq: row.get::<_, i64>(0)?.unsigned_abs(),
                        kind: Kind::of(kind.as_deref().unwrap_or_default()),
                        bytes: usize::try_from(row.get::<_, i64>(2)?).unwrap_or_default(),
                    })
                })
                .map_err(sql)?
                .collect::<std::result::Result<_, _>>()
                .map_err(sql)
        })
    }

    /// How many turns started before event `seq`. It reads the whole log up to there.
    pub(crate) fn turns_before(&self, thread_id: &str, seq: u64) -> Result<u32> {
        self.with(|db| {
            db.prepare_cached(TURNS_BEFORE)
                .map_err(sql)?
                .query_row(params![thread_id, whole(seq)], |row| row.get(0))
                .map_err(sql)
        })
    }

    /// At most `limit` of the session's events after event `after`, oldest first.
    pub(crate) fn events_from(&self, thread_id: &str, after: i64, limit: usize) -> Result<Vec<StoredEvent>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.with(|db| {
            let mut statement = db.prepare_cached(FROM).map_err(sql)?;
            read_events(&mut statement, params![thread_id, after, limit], thread_id)
        })
    }

    /// The last event up to `seq` that started or ended a turn.
    pub(crate) fn turn_mark(&self, thread_id: &str, seq: i64) -> Result<Option<StoredEvent>> {
        self.with(|db| {
            let mut statement = db.prepare_cached(TURN_MARK).map_err(sql)?;
            Ok(read_events(&mut statement, params![thread_id, seq], thread_id)?.pop())
        })
    }

    /// How many messages wait for each session's agent (`queued_turns`). A session with none is not in it.
    pub(crate) fn owed_counts(&self) -> Result<HashMap<String, usize>> {
        self.with(|db| {
            db.prepare_cached("select thread_id, count(*) from queued_turns group by thread_id")
                .map_err(sql)?
                .query_map([], |row| Ok((row.get(0)?, row.get::<_, u32>(1)? as usize)))
                .map_err(sql)?
                .collect::<std::result::Result<_, _>>()
                .map_err(sql)
        })
    }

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

fn whole(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

#[cfg(feature = "core-test-support")]
impl super::Store {
    /// The folder of the sessions that have no project, for a session a test plays.
    pub(crate) fn set_folder_of_no_project(&self, folder: &std::path::Path) -> Result<()> {
        let insert = "insert or replace into projects (id, name, path, added_at) values ('', '', ?1, 0)";
        self.db
            .execute(insert, [folder.to_string_lossy()])
            .map(drop)
            .map_err(sql)
    }
}
