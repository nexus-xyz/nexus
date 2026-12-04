//! The local children this computer runs: one row per Gateway session (`cs_…`) with its thread here.

use rusqlite::{OptionalExtension, params};

use super::{Result, Store, sql};

pub(crate) const SCHEMA: &str = "
create table if not exists local_children (
  session_id text primary key,
  thread_id text not null unique
);
";

impl Store {
    /// Keeps that Gateway session `session` runs as thread `thread`. A second write changes nothing.
    pub(crate) fn set_local_child(&self, session: &str, thread: &str) -> Result<()> {
        self.db
            .execute(
                "insert or ignore into local_children (session_id, thread_id) values (?1, ?2)",
                params![session, thread],
            )
            .map_err(sql)?;
        Ok(())
    }

    /// The Gateway session thread `thread` runs as, when it is a local child.
    pub(crate) fn local_child_session(&self, thread: &str) -> Result<Option<String>> {
        self.db
            .query_row(
                "select session_id from local_children where thread_id = ?1",
                [thread],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)
    }
}
