//! What each command of the core protocol answered, by its idempotency key ([`crate::command_answers`]).

use rusqlite::{OptionalExtension, params};

use super::{Store, sql};
use crate::Result;

pub(super) const SCHEMA: &str = "
create table if not exists command_answers (
  key text primary key,
  call text not null,
  answer text not null,
  at integer not null
);
create index if not exists command_answers_at on command_answers (at);
";

/// How long the protocol keeps a key.
pub(crate) const KEEP_MS: i64 = 24 * 60 * 60 * 1000;

impl Store {
    /// The call that came with `key`, and its answer. A key older than [`KEEP_MS`] is a new one.
    pub(crate) fn command_answer(&self, key: &str, now: i64) -> Result<Option<(String, String)>> {
        self.db
            .prepare_cached("select call, answer from command_answers where key = ?1 and at >= ?2")
            .map_err(sql)?
            .query_row(params![key, now - KEEP_MS], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()
            .map_err(sql)
    }

    pub(crate) fn keep_command_answer(&self, key: &str, call: &str, answer: &str, now: i64) -> Result<()> {
        self.db
            .execute("delete from command_answers where at < ?1", [now - KEEP_MS])
            .map_err(sql)?;
        self.db
            .execute(
                "insert or replace into command_answers (key, call, answer, at) values (?1, ?2, ?3, ?4)",
                params![key, call, answer, now],
            )
            .map(drop)
            .map_err(sql)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_a_new_one_after_a_day() -> Result<()> {
        let store = Store::in_memory()?;
        store.keep_command_answer("k", "call", "{}", 10)?;
        let kept = Some(("call".to_owned(), "{}".to_owned()));
        assert_eq!(store.command_answer("k", 10 + KEEP_MS)?, kept);
        assert_eq!(store.command_answer("k", 11 + KEEP_MS)?, None);
        Ok(())
    }
}
