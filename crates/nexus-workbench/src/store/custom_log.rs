//! The log of a session on an agent of the person's own, for the core protocol's reads ([`Log`]). Its events are in
//! `custom_events`, which can hold a row that this version cannot read. Such a row becomes a notice, never a gap.

use rusqlite::{OptionalExtension as _, Row, params};

use super::custom::{CustomEvent, CustomEventBody, HistoryScope, push_custom_event};
use super::{Store, sql};
use crate::Result;
use crate::event::{StoredEvent, UNREADABLE, WbEvent};
use crate::session_log::Log;

/// An event's kind. None for a row that is not JSON.
const KIND: &str = "case when json_valid(cast(body as text)) then json_extract(cast(body as text), '$.kind') end";

impl CustomEvent {
    /// The event as a normal log has it. None: the stored row has no place in the log.
    pub fn stored(self, thread_id: &str) -> Option<StoredEvent> {
        let (seq, event) = match self.body {
            CustomEventBody::Event(event) => (self.seq?, *event),
            CustomEventBody::Gap => (self.seq?, WbEvent::notice(UNREADABLE)),
            CustomEventBody::Missing { through } => (through, WbEvent::notice(UNREADABLE)),
        };
        Some(StoredEvent {
            thread_id: thread_id.to_owned(),
            seq,
            at: self.at.unwrap_or_default(),
            event,
        })
    }
}

/// The log of one session, while the caller holds the store.
pub(crate) struct CustomLog<'a> {
    store: &'a Store,
    thread_id: &'a str,
}

impl Store {
    /// The log of session `thread_id`. An error: `scope` has no such session.
    pub(crate) fn custom_log<'a>(&'a self, scope: &HistoryScope, thread_id: &'a str) -> Result<CustomLog<'a>> {
        self.custom_thread(scope, thread_id)?;
        Ok(CustomLog { store: self, thread_id })
    }
}

/// The event of a row that a query picked by its kind.
fn picked(row: &Row<'_>, thread_id: &str) -> Result<Option<StoredEvent>> {
    let mut events = Vec::new();
    push_custom_event(&mut events, &mut None, row)?;
    let readable = events
        .into_iter()
        .find(|event| matches!(event.body, CustomEventBody::Event(_)));
    Ok(readable.and_then(|event| event.stored(thread_id)))
}

impl CustomLog<'_> {
    /// The seq of the `TurnStart` of turn `turn_id`.
    pub(crate) fn turn_start(&self, turn_id: &str) -> Result<Option<i64>> {
        let starts = self.of_kinds(&["turnStart"], 0, i64::MAX)?;
        let start = starts
            .iter()
            .find(|stored| matches!(&stored.event, WbEvent::TurnStart { turn_id: id } if id == turn_id));
        Ok(start.map(|stored| stored.seq))
    }
}

impl Log for CustomLog<'_> {
    fn head(&self) -> Result<i64> {
        let db = &self.store.db;
        db.prepare_cached(
            "select coalesce(max(seq), 0) from custom_events
             where thread_id = ?1 and typeof(seq) = 'integer' and seq > 0",
        )
        .map_err(sql)?
        .query_row([self.thread_id], |row| row.get(0))
        .map_err(sql)
    }

    fn from(&self, after: i64, limit: usize) -> Result<Vec<StoredEvent>> {
        let db = &self.store.db;
        let mut statement = db
            .prepare_cached(
                "select seq, at, body from custom_events
                 where thread_id = ?1 and typeof(seq) = 'integer' and seq > ?2 order by seq limit ?3",
            )
            .map_err(sql)?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut rows = statement
            .query(params![self.thread_id, after.max(0), limit])
            .map_err(sql)?;
        let (mut events, mut previous) = (Vec::new(), Some(after.max(0)));
        while let Some(row) = rows.next().map_err(sql)? {
            push_custom_event(&mut events, &mut previous, row)?;
        }
        Ok(events
            .into_iter()
            .filter_map(|event| event.stored(self.thread_id))
            .collect())
    }

    fn of_kinds(&self, kinds: &[&str], after: i64, before: i64) -> Result<Vec<StoredEvent>> {
        let db = &self.store.db;
        let mut statement = db
            .prepare_cached(&format!(
                "select seq, at, body from custom_events
                 where thread_id = ?1 and typeof(seq) = 'integer' and seq > ?2 and seq < ?3
                   and {KIND} in (select value from json_each(?4)) order by seq",
            ))
            .map_err(sql)?;
        let kinds = serde_json::to_string(kinds).map_err(sql)?;
        let mut rows = statement
            .query(params![self.thread_id, after.max(0), before, kinds])
            .map_err(sql)?;
        let mut events = Vec::new();
        while let Some(row) = rows.next().map_err(sql)? {
            events.extend(picked(row, self.thread_id)?);
        }
        Ok(events)
    }

    fn turn_mark(&self, seq: i64) -> Result<Option<StoredEvent>> {
        let db = &self.store.db;
        let mark: Option<i64> = db
            .prepare_cached(&format!(
                "select seq from custom_events
                 where thread_id = ?1 and typeof(seq) = 'integer' and seq > 0 and seq <= ?2
                   and {KIND} in ('turnStart', 'turnEnd') order by seq desc limit 1",
            ))
            .map_err(sql)?
            .query_row(params![self.thread_id, seq], |row| row.get(0))
            .optional()
            .map_err(sql)?;
        let Some(mark) = mark else { return Ok(None) };
        let marks = self.of_kinds(&["turnStart", "turnEnd"], mark - 1, mark.saturating_add(1))?;
        Ok(marks.into_iter().next())
    }
}
