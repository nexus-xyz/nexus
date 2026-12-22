use super::super::{Store, tests::record};
use super::*;

#[test]
fn deleting_a_synced_session_leaves_a_marker_with_its_owner() -> Result<()> {
    let store = Store::in_memory()?;
    for id in ["synced", "local"] {
        store.insert_thread(&record(id, "s"))?;
    }
    store
        .db
        .execute_batch(
            "create table session_sync_outbox (thread_id text primary key, batch text not null);
             insert into session_sync_outbox values ('synced', 'b');
             insert into session_sync_threads (thread_id, scope, owner, sync_id) values ('synced', 's', 'u', 'copy');",
        )
        .map_err(sql)?;
    store.delete_thread("synced")?;
    store.delete_thread("local")?;
    let count = |table: &str| {
        store
            .db
            .query_row(&format!("select count(*) from {table}"), [], |row| row.get::<_, i64>(0))
            .map_err(sql)
    };
    assert_eq!(count("session_sync_threads")?, 0);
    assert_eq!(count("session_sync_outbox")?, 0);
    let marker = store
        .db
        .query_row("select sync_id, scope, owner from session_sync_deletions", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .map_err(sql)?;
    assert_eq!(marker, ("copy".to_string(), "s".to_string(), "u".to_string()));
    assert_eq!(count("session_sync_deletions")?, 1);
    Ok(())
}
