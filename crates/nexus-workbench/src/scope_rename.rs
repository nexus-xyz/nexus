//! Move a session ledger key to a new name, for an organization that renamed its handle.
//!
//! Desktop keys its sessions by `<gateway>|<org handle>` ([`crate::session_scope`]). A handle can change. Without a
//! move, the sessions of the old key stay on disk but no longer show. [`rename`] moves every row of the old key in one
//! transaction, in every built-in table that has a `scope` column. Local ACP moves with its approvals.
//!
//! [`rename_org`] also deletes the old handle's project link rows and drops ([`crate::project_links`]), in the same
//! transaction. Those are keyed by the Projects mode's key, `<gateway without a trailing />|<person>|<org handle>`, one
//! per person signed in on this computer. They are deleted, not moved. The window sends the new handle's picks and
//! drops again, and the store orders those by revision. A moved row would skip that order, and an old pick could take
//! back a folder the new handle dropped. A row left under the old handle would still count for
//! [`crate::project_links::own_copy`], which reads every key.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, ffi};

use crate::store::layout;

/// How long a move waits for another writer (a running session) before it gives up until the next sign-in.
const BUSY: Duration = Duration::from_secs(10);

/// How many rows moved, how many stayed because the new key already had the same row, and how many project link rows
/// and drops of the old key were deleted.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    pub rows: usize,
    pub kept: usize,
    pub links: usize,
}

/// The tables keyed by the Projects mode's key (their `gateway` column) whose rows of the old handle are deleted.
const LINK_TABLES: [&str; 2] = ["project_links", "project_link_drops"];

/// Move built-in rows of scope `from` to scope `to` in the store at `path`, in one transaction.
///
/// A row whose key already exists under `to` stays under `from` (`kept`): the new key's row wins. A second run moves
/// nothing more. A store that does not exist yet has nothing to move. One that only a newer app may write is an error.
pub fn rename(path: &Path, from: &str, to: &str) -> rusqlite::Result<Moved> {
    move_rows(path, from, to, None)
}

/// Organization handle `from` became `to` on `gateway`: [`rename`] of its session key `<gateway>|<handle>`, and the
/// old handle's project link rows and drops deleted for every person, in the same transaction.
pub fn rename_org(path: &Path, gateway: &str, from: &str, to: &str) -> rusqlite::Result<Moved> {
    move_rows(
        path,
        &format!("{gateway}|{from}"),
        &format!("{gateway}|{to}"),
        Some((gateway.trim_end_matches('/'), from)),
    )
}

/// Whether `key` is a Projects mode key of `handle` on the gateway `base`: `<base>|<person>|<handle>`. The same shape
/// as the rename's move of the Projects mode file (`org_rename::carry` in nexus-desktop-services).
fn old_link_key(key: &str, base: &str, handle: &str) -> bool {
    key.strip_prefix(base)
        .and_then(|rest| rest.strip_suffix(&format!("|{handle}")))
        .is_some_and(|person| person.starts_with('|') && !person[1..].contains('|'))
}

fn move_rows(path: &Path, from: &str, to: &str, links: Option<(&str, &str)>) -> rusqlite::Result<Moved> {
    if from == to || !path.exists() {
        return Ok(Moved::default());
    }
    let mut db = Connection::open(path)?;
    db.busy_timeout(BUSY)?;
    layout::admit(&db, layout::STEPS).map_err(|error| {
        rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_READONLY), Some(error.to_string()))
    })?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut moved = Moved::default();
    for table in scoped_tables(&tx)? {
        let quoted = table.replace('"', "\"\"");
        moved.rows += tx.execute(
            &format!("update or ignore \"{quoted}\" set scope = ?2 where scope = ?1"),
            [from, to],
        )?;
        moved.kept += tx.query_row(
            &format!("select count(*) from \"{quoted}\" where scope = ?1"),
            [from],
            |row| row.get::<_, i64>(0),
        )? as usize;
    }
    if let Some((base, handle)) = links {
        for table in LINK_TABLES {
            if !has_table(&tx, table)? {
                continue;
            }
            let keys: Vec<String> = tx
                .prepare(&format!("select distinct gateway from {table}"))?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for key in keys.iter().filter(|key| old_link_key(key, base, handle)) {
                moved.links += tx.execute(&format!("delete from {table} where gateway = ?1"), [key])?;
            }
        }
    }
    tx.commit()?;
    Ok(moved)
}

/// The scopes of the sessions in the store at `path` that start with `prefix`, such as `<gateway>|`. No store is none.
pub fn scopes_with_prefix(path: &Path, prefix: &str) -> rusqlite::Result<BTreeSet<String>> {
    if !path.exists() {
        return Ok(BTreeSet::new());
    }
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(BUSY)?;
    let has_threads = db
        .query_row(
            "select 1 from sqlite_master where type = 'table' and name = 'threads'",
            [],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if !has_threads {
        return Ok(BTreeSet::new());
    }
    let mut statement = db.prepare("select distinct scope from threads where substr(scope, 1, length(?1)) = ?1")?;
    let scopes = statement.query_map([prefix], |row| row.get::<_, String>(0))?;
    scopes.collect()
}

/// Whether the store has `table`: a store from before project links has none.
fn has_table(db: &Connection, table: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "select exists(select 1 from sqlite_master where type = 'table' and name = ?1)",
        [table],
        |row| row.get(0),
    )
}

/// The ordinary tables with a `scope` column.
fn scoped_tables(db: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut statement = db.prepare(
        "select m.name from sqlite_master m join pragma_table_info(m.name) c
         where m.type = 'table' and m.sql not like 'create virtual%' and c.name = 'scope'
           and m.name <> 'custom_threads'",
    )?;
    let tables = statement.query_map([], |row| row.get::<_, String>(0))?;
    tables.collect()
}

#[cfg(test)]
#[path = "scope_rename_tests.rs"]
mod tests;
