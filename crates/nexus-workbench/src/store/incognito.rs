//! The incognito sessions in this file, in a table of their own, so a start after a crash still finds and deletes them
//! ([`crate::incognito`]). An app from before it ignores the table: there such a session stays until it is deleted.

use rusqlite::{Connection, params};

use super::layout::Step;
use super::{Store, sql};
use crate::Result;

pub(super) const STEP: Step = Step {
    min_writer: 1,
    only_adds: true,
    // `deleted`: its rows and files are gone, but the write-ahead log may still hold the rows.
    // `incognito_uploads`: the uploads that a session takes, noted before they move, so a move that fails halfway
    // still finds them where they were sent.
    run: |db| {
        db.execute_batch(
            "create table incognito_sessions (thread_id text primary key, deleted integer not null default 0);
             create table incognito_uploads (thread_id text not null, upload_id text not null,
                                             primary key (thread_id, upload_id));",
        )
    },
};

fn exists(db: &Connection) -> Result<bool> {
    db.prepare_cached(
        "select exists (select 1 from main.sqlite_master where type = 'table' and name = 'incognito_sessions')",
    )
    .and_then(|mut query| query.query_row([], |row| row.get(0)))
    .map_err(sql)
}

/// Deletes from `copy`, a whole copy of the store ([`super::layout`]), every incognito session it holds, open or left
/// by a crash, with its mark. It reads no layout of its own: each table with a `thread_id` or `parent_thread_id`
/// column loses the sessions' rows. `secure_delete` zeroes what they held. The copy keeps its page numbers and rowids.
pub(super) fn clean_copy(copy: &Connection) -> rusqlite::Result<()> {
    let marked: bool = copy.query_row(
        "select exists (select 1 from sqlite_master where type = 'table' and name = 'incognito_sessions')",
        [],
        |row| row.get(0),
    )?;
    if !marked {
        return Ok(());
    }
    copy.pragma_update(None, "secure_delete", true)?;
    let keyed = copy
        .prepare(
            "select m.name, c.name from sqlite_master m join pragma_table_info(m.name) c
             where m.type = 'table' and m.name <> 'incognito_sessions' and c.name in ('thread_id', 'parent_thread_id')",
        )?
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let sessions = "(select thread_id from incognito_sessions)";
    let tx = copy.unchecked_transaction()?;
    // A command's output is under its command, which goes below.
    if keyed.iter().any(|(table, _)| table == "terminal_commands") {
        tx.execute(
            &format!(
                "delete from terminal_command_events where command_id in
                 (select id from terminal_commands where thread_id in {sessions})"
            ),
            [],
        )?;
    }
    for (table, column) in &keyed {
        tx.execute(&format!("delete from \"{table}\" where \"{column}\" in {sessions}"), [])?;
    }
    tx.execute(&format!("delete from threads where id in {sessions}"), [])?;
    tx.execute("delete from incognito_sessions", [])?;
    tx.commit()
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

    /// Notes that incognito session `id` takes upload `upload`, before the upload moves.
    pub(crate) fn note_incognito_upload(&self, id: &str, upload: &str) -> Result<()> {
        self.db
            .execute(
                "insert or ignore into incognito_uploads (thread_id, upload_id) values (?1, ?2)",
                params![id, upload],
            )
            .map(drop)
            .map_err(sql)
    }

    /// The uploads that incognito session `id` took, or tried to.
    pub(crate) fn incognito_uploads(&self, id: &str) -> Result<Vec<String>> {
        let mut query = self
            .db
            .prepare_cached("select upload_id from incognito_uploads where thread_id = ?1")
            .map_err(sql)?;
        let ids = query
            .query_map([id], |row| row.get(0))
            .map_err(sql)?
            .collect::<rusqlite::Result<Vec<String>>>()
            .map_err(sql)?;
        Ok(ids)
    }

    /// Whether session `id` is incognito. Its messages then stay out of search: FTS5 keeps deleted text in its pages.
    pub(super) fn holds_incognito(&self, id: &str) -> bool {
        self.db
            .prepare_cached("select exists (select 1 from incognito_sessions where thread_id = ?1)")
            .and_then(|mut query| query.query_row([id], |row| row.get(0)))
            // No table: no session here can be incognito ([`Store::mark_incognito`]). Another failure keeps the
            // message out of search: that costs a search hit, never an incognito message.
            .unwrap_or_else(|_| exists(&self.db).unwrap_or(true))
    }

    /// Deletes incognito session `id` with all its rows, and overwrites what they held in the file: the store's
    /// connection always has `secure_delete`, which zeroes each freed page, and a checkpoint takes the pages out of the
    /// write-ahead log. A reader can hold the log, and then the session's mark stays, so the next delete or start tries
    /// again ([`crate::incognito::recover`]).
    /// `files_gone`: its files outside the store went too. Else the mark stays for good, so the next start tries again.
    pub(crate) fn delete_incognito(&self, id: &str, files_gone: bool) -> Result<()> {
        self.delete_thread(id)?;
        self.db
            .execute(
                "update incognito_sessions set deleted = ?2 where thread_id = ?1",
                params![id, files_gone],
            )
            .map_err(sql)?;
        // Its uploads are noted until they are gone, as its mark is.
        if files_gone {
            self.db
                .execute("delete from incognito_uploads where thread_id = ?1", [id])
                .map_err(sql)?;
        }
        if let Err(error) = self.truncate_log() {
            eprintln!("nexus-workbench: {id}: the incognito session's pages wait for the next try: {error}");
            return Ok(());
        }
        // The log is empty: every session deleted before it is gone from the file too.
        self.db
            .execute("delete from incognito_sessions where deleted = 1", [])
            .map_err(sql)?;
        Ok(())
    }

    /// Empties the write-ahead log into the file, at once or not at all: it never waits for a reader, so neither a
    /// delete nor the engine's start ([`crate::incognito::recover`]) is held up by another app's read.
    fn truncate_log(&self) -> Result<()> {
        self.db.busy_timeout(std::time::Duration::ZERO).map_err(sql)?;
        let busy = self
            .db
            .query_row("pragma wal_checkpoint(truncate)", [], |row| row.get::<_, i64>(0));
        self.db.busy_timeout(super::BUSY_WAIT).map_err(sql)?;
        match busy.map_err(sql)? {
            0 => Ok(()),
            _ => Err("a reader holds the log".into()),
        }
    }
}
