//! What earlier builds kept to sync a session through Gateway. This build syncs nothing, but a session that is deleted
//! here must also go from Gateway: its deletion marker keeps the id and the owner of that copy.

use rusqlite::Connection;

use super::{Result, sql};

/// `session_sync_threads` binds a session to its copy on Gateway and names the copy's `owner`. `session_sync_deletions`
/// holds the copies that Gateway must still remove.
/// `session_server_sessions` and `session_server_old_copies` are the same for the copies that Gateway's session server
/// held. `deleted_copies.rs` reads the waiting ones.
pub(super) const SCHEMA: &str = "
create table if not exists session_sync_threads (
  thread_id text primary key,
  scope text not null,
  owner text not null,
  sync_id text not null unique,
  confirmed integer not null default 0 check (confirmed >= 0),
  epoch integer check (epoch >= 0),
  last_attempt integer not null default 0
);
create index if not exists session_sync_identity on session_sync_threads (scope, owner, last_attempt);
create table if not exists session_sync_deletions (
  sync_id text primary key,
  thread_id text not null,
  scope text not null,
  owner text not null,
  last_attempt integer not null default 0
);
create index if not exists session_sync_deletion_identity on session_sync_deletions (scope, owner, last_attempt);
create table if not exists session_server_sessions (
  scope text not null, owner text not null, sync_id text not null, local text not null,
  server_id text not null, sealed_deleted integer not null default 0,
  primary key(scope,owner,sync_id)
);
create table if not exists session_server_old_copies (
  scope text not null, owner text not null, server_id text not null,
  primary key(scope,owner,server_id)
);
";

/// Deletes what earlier builds kept of the session, and leaves a deletion marker for its copy on Gateway.
pub(super) fn delete(db: &Connection, thread_id: &str) -> Result<()> {
    db.execute(
        "insert into session_sync_deletions (thread_id, scope, owner, sync_id, last_attempt)
         select thread_id, scope, owner, sync_id, last_attempt from session_sync_threads where thread_id = ?1",
        [thread_id],
    )
    .map_err(sql)?;
    db.execute("delete from session_sync_threads where thread_id = ?1", [thread_id])
        .map_err(sql)?;
    // Only a store that an earlier build used has these.
    for table in ["session_sync_outbox", "cli_transcripts"] {
        if db.table_exists(None, table).map_err(sql)? {
            db.execute(&format!("delete from {table} where thread_id = ?1"), [thread_id])
                .map_err(sql)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "old_sync_tests.rs"]
mod tests;
