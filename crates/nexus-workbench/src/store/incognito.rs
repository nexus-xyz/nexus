//! The incognito sessions in this file, in a table of their own, so a start after a crash still finds and deletes them
//! ([`crate::incognito`]). An app from before it ignores the table: there such a session stays until it is deleted.

use rusqlite::{Connection, params};

use super::layout::Step;
use super::{Store, sql};
use crate::Result;

pub(super) const STEP: Step = Step {
    min_writer: 1,
    only_adds: true,
    run: |db| db.execute_batch("create table incognito_sessions (thread_id text primary key);"),
};

fn exists(db: &Connection) -> Result<bool> {
    db.prepare_cached(
        "select exists (select 1 from main.sqlite_master where type = 'table' and name = 'incognito_sessions')",
    )
    .and_then(|mut query| query.query_row([], |row| row.get(0)))
    .map_err(sql)
}

impl Store {
    /// Marks session `id` incognito. Without the table it can't be found after a crash, so it does not start.
    pub(crate) fn mark_incognito(&self, id: &str) -> Result<()> {
        if !exists(&self.db)? {
            return Err("This computer's session store can't hold an incognito session yet. Restart Nexus.".into());
        }
        self.db
            .execute(
                "insert or ignore into incognito_sessions (thread_id) values (?1)",
                params![id],
            )
            .map_err(sql)?;
        Ok(())
    }

    /// Every incognito session in this file.
    pub(crate) fn incognito_sessions(&self) -> Result<Vec<String>> {
        if !exists(&self.db)? {
            return Ok(Vec::new());
        }
        let mut query = self
            .db
            .prepare_cached("select thread_id from incognito_sessions")
            .map_err(sql)?;
        let ids = query
            .query_map([], |row| row.get(0))
            .map_err(sql)?
            .collect::<rusqlite::Result<Vec<String>>>()
            .map_err(sql)?;
        Ok(ids)
    }

    /// Deletes incognito session `id` with all its rows, and overwrites what they held in the file: `secure_delete`
    /// zeroes the freed pages, and a checkpoint takes them out of the write-ahead log when no reader holds it.
    pub(crate) fn delete_incognito(&self, id: &str) -> Result<()> {
        self.db.pragma_update(None, "secure_delete", true).map_err(sql)?;
        let deleted = self.delete_thread(id).and_then(|()| {
            self.db
                .execute("delete from incognito_sessions where thread_id = ?1", [id])
                .map(drop)
                .map_err(sql)
        });
        let _ = self.db.pragma_update(None, "secure_delete", false);
        deleted?;
        if let Err(error) = self.db.query_row("pragma wal_checkpoint(truncate)", [], |_| Ok(())) {
            eprintln!("nexus-workbench: an incognito session's pages wait for the next checkpoint: {error}");
        }
        Ok(())
    }
}
