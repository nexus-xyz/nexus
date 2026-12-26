//! The person's messages that their agent has not been given yet (queued_turns.rs), by the seq of their `User` row.
//!
//! A row is written in the transaction that logs its message ([`crate::queued_turns`]), and deleted when the agent is
//! given the message, or when it is cancelled or dropped. So a host that dies keeps every message it owed its agent,
//! and its next start queues them again. `LiveState::turns` stays the running order; this table only survives it.
//!
//! `at` is when the message was logged. It is below zero while the person holds the message themselves. So the hold
//! goes with the row, and an app from before it reads the same columns.

use std::collections::HashSet;

use rusqlite::{Connection, params};

use super::{Reader, Store, sql};
use crate::Result;

pub(super) const SCHEMA: &str = "
create table if not exists queued_turns (
  thread_id text not null,
  seq integer not null,
  at integer not null,
  primary key (thread_id, seq)
);
";

const IS_HELD: &str = "select exists (select 1 from queued_turns where thread_id = ?1 and seq = ?2)
                   and (select json_extract(body, '$.held') from events
                        where thread_id = ?1 and seq > ?2 and json_extract(body, '$.kind') = 'queueNoticeHold'
                          and json_extract(body, '$.seq') = ?2
                        order by seq desc limit 1)";

/// A message owed to the agent: the seq of its `User` row, and when it was logged.
pub(crate) type Owed = (i64, i64);

impl Store {
    /// The person holds owed message `seq` themselves (`on`), or no longer. Whether that changed.
    pub(crate) fn hold_owed(&self, thread_id: &str, seq: i64, on: bool) -> Result<bool> {
        self.db
            .execute(
                "update queued_turns set at = -at where thread_id = ?1 and seq = ?2 and (at < 0) <> ?3",
                params![thread_id, seq, on],
            )
            .map(|changed| changed > 0)
            .map_err(sql)
    }

    /// Notes that the agent of session `thread_id` is owed message `seq`, logged at `at`. Run it in the transaction
    /// that logs the message.
    pub(crate) fn owe_turn(&self, thread_id: &str, seq: i64, at: i64) -> Result<()> {
        self.db
            .execute(
                "insert or ignore into queued_turns (thread_id, seq, at) values (?1, ?2, ?3)",
                params![thread_id, seq, at],
            )
            .map(drop)
            .map_err(sql)
    }

    /// Message `seq` is no longer owed: given to the agent, cancelled or dropped. Whether it was owed.
    pub(crate) fn settle_turn(&self, thread_id: &str, seq: i64) -> Result<bool> {
        self.db
            .execute(
                "delete from queued_turns where thread_id = ?1 and seq = ?2",
                params![thread_id, seq],
            )
            .map(|deleted| deleted > 0)
            .map_err(sql)
    }

    /// Whether owed message `seq` is kept: the last `QueueNoticeHold` row about it holds it ([`crate::kept_line`]).
    pub(crate) fn is_held(&self, thread_id: &str, seq: i64) -> Result<bool> {
        is_held(&self.db, thread_id, seq)
    }

    /// Every session's owed messages: its id, and each message's seq and when it was logged, oldest first.
    pub(crate) fn owed_turns(&self) -> Result<Vec<(String, Vec<Owed>)>> {
        let mut statement = self
            .db
            .prepare_cached("select thread_id, seq, at from queued_turns order by thread_id, seq")
            .map_err(sql)?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?, row.get(2)?)))
            .map_err(sql)?;
        let mut owed: Vec<(String, Vec<Owed>)> = Vec::new();
        for row in rows {
            let (thread_id, seq, at) = row.map_err(sql)?;
            match owed.last_mut() {
                Some((last, seqs)) if *last == thread_id => seqs.push((seq, at)),
                _ => owed.push((thread_id, vec![(seq, at)])),
            }
        }
        Ok(owed)
    }
}

fn is_held(db: &Connection, thread_id: &str, seq: i64) -> Result<bool> {
    db.prepare_cached(IS_HELD)
        .map_err(sql)?
        .query_row(params![thread_id, seq], |row| row.get::<_, Option<bool>>(0))
        .map(|held| held == Some(true))
        .map_err(sql)
}

impl Reader {
    /// The messages the agent of session `thread_id` is owed.
    pub(crate) fn owed_messages(&self, thread_id: &str) -> Result<HashSet<i64>> {
        self.with(|db| {
            db.prepare_cached("select seq from queued_turns where thread_id = ?1")
                .map_err(sql)?
                .query_map([thread_id], |row| row.get(0))
                .map_err(sql)?
                .collect::<std::result::Result<_, _>>()
                .map_err(sql)
        })
    }

    /// The owed messages of session `thread_id` that the person holds themselves.
    pub(crate) fn held_by_person(&self, thread_id: &str) -> Result<HashSet<i64>> {
        self.with(|db| {
            db.prepare_cached("select seq from queued_turns where thread_id = ?1 and at < 0")
                .map_err(sql)?
                .query_map([thread_id], |row| row.get(0))
                .map_err(sql)?
                .collect::<std::result::Result<_, _>>()
                .map_err(sql)
        })
    }

    /// Which of the owed messages `seqs` are kept ([`Store::is_held`]).
    pub(crate) fn held_among(&self, thread_id: &str, seqs: &HashSet<i64>) -> Result<HashSet<i64>> {
        self.with(|db| {
            let mut held = HashSet::new();
            for &seq in seqs {
                if is_held(db, thread_id, seq)? {
                    held.insert(seq);
                }
            }
            Ok(held)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owed_message_is_settled_once() -> Result<()> {
        let store = Store::in_memory()?;
        store.owe_turn("t1", 5, 10)?;
        store.owe_turn("t1", 3, 10)?;
        store.owe_turn("t2", 4, 10)?;
        assert_eq!(
            store.owed_turns()?,
            [("t1".into(), vec![(3, 10), (5, 10)]), ("t2".into(), vec![(4, 10)])]
        );
        assert!(store.settle_turn("t1", 3)?);
        assert!(!store.settle_turn("t1", 3)?, "settled already");
        assert!(store.hold_owed("t1", 5, true)?);
        assert!(!store.hold_owed("t1", 5, true)?, "held already");
        store.owe_turn("t1", 5, 20)?;
        assert_eq!(store.reader().held_by_person("t1")?, HashSet::from([5]));
        assert!(store.hold_owed("t1", 5, false)?);
        assert!(!store.hold_owed("t1", 3, true)?, "not owed");
        assert_eq!(store.reader().held_by_person("t1")?, HashSet::new());
        assert_eq!(
            store.owed_turns()?,
            [("t1".into(), vec![(5, 10)]), ("t2".into(), vec![(4, 10)])]
        );
        Ok(())
    }
}
