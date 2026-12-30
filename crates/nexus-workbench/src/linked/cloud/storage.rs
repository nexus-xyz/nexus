//! The cloud children of each session: one row per child that Gateway runs ([`super::CloudChild`]).

use rusqlite::{OptionalExtension, params};

use super::{Reader, Result, Store, sql};
use crate::event::SessionAgent;
use crate::linked::cloud::CloudChild;

pub(crate) const SCHEMA: &str = "
create table if not exists cloud_children (
  id text primary key,
  parent_thread_id text not null,
  idempotency_key text not null,
  title text not null,
  agent text not null,
  model text,
  repo text,
  depth integer not null,
  created_at integer not null,
  delivered_seq integer not null default 0,
  delivered_end integer not null default 0,
  unique (parent_thread_id, idempotency_key)
);
create index if not exists cloud_children_parent on cloud_children (parent_thread_id, created_at);
";

/// A table made before the read marks existed gets them, unread.
pub(crate) fn migrate(db: &rusqlite::Connection) -> Result<()> {
    for column in ["delivered_seq", "delivered_end"] {
        let has: i64 = db
            .query_row(
                "select count(*) from pragma_table_info('cloud_children') where name = ?1",
                [column],
                |row| row.get(0),
            )
            .map_err(sql)?;
        if has == 0 {
            db.execute_batch(&format!(
                "alter table cloud_children add column {column} integer not null default 0"
            ))
            .map_err(sql)?;
        }
    }
    Ok(())
}

const COLUMNS: &str = "id, parent_thread_id, idempotency_key, title, agent, model, repo, depth, created_at";
const READ_COLUMNS: &str =
    "id, parent_thread_id, idempotency_key, title, agent, model, repo, depth, created_at, delivered_seq, delivered_end";

/// A row, or None for an agent this build does not know (a later build's row).
fn read(row: &rusqlite::Row) -> rusqlite::Result<Option<CloudChild>> {
    let agent: String = row.get(4)?;
    let Some(agent) = SessionAgent::parse(&agent) else {
        return Ok(None);
    };
    Ok(Some(CloudChild {
        id: row.get(0)?,
        parent_id: row.get(1)?,
        key: row.get(2)?,
        title: row.get(3)?,
        agent,
        model: row.get(5)?,
        repo: row.get(6)?,
        depth: row.get(7)?,
        created_at: row.get(8)?,
        delivered_seq: row.get(9)?,
        delivered_end: row.get(10)?,
    }))
}

impl Reader {
    /// The local session that started this Gateway child.
    pub(crate) fn cloud_parent_thread(&self, child: &str) -> Result<Option<String>> {
        self.with(|db| {
            db.query_row(
                "select parent_thread_id from cloud_children where id = ?1",
                [child],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)
        })
    }

    /// Every cloud child this computer started, oldest first. The app files each one under its parent.
    pub fn cloud_children(&self) -> Result<Vec<CloudChild>> {
        self.with(|db| {
            let mut statement = db
                .prepare_cached(&format!(
                    "select {READ_COLUMNS} from cloud_children order by created_at, id"
                ))
                .map_err(sql)?;
            let rows = statement.query_map([], read).map_err(sql)?;
            let rows = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(sql)?;
            Ok(rows.into_iter().flatten().collect())
        })
    }
}

impl Store {
    /// Keeps a cloud child. A second row with the same id or the same parent and key changes nothing.
    pub(crate) fn insert_cloud_child(&self, child: &CloudChild) -> Result<()> {
        self.db
            .execute(
                &format!(
                    "insert or ignore into cloud_children ({COLUMNS}) values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
                ),
                params![
                    child.id,
                    child.parent_id,
                    child.key,
                    child.title,
                    child.agent.as_str(),
                    child.model,
                    child.repo,
                    child.depth,
                    child.created_at,
                ],
            )
            .map_err(sql)?;
        Ok(())
    }

    /// The parent's cloud children, oldest first.
    pub(crate) fn cloud_children(&self, parent_id: &str) -> Result<Vec<CloudChild>> {
        let mut statement = self
            .db
            .prepare_cached(&format!(
                "select {READ_COLUMNS} from cloud_children where parent_thread_id = ?1 order by created_at, id"
            ))
            .map_err(sql)?;
        let rows = statement.query_map([parent_id], read).map_err(sql)?;
        let rows = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(sql)?;
        Ok(rows.into_iter().flatten().collect())
    }

    /// The parent's cloud child started with `key`.
    pub(crate) fn cloud_child_by_key(&self, parent_id: &str, key: &str) -> Result<Option<CloudChild>> {
        self.db
            .query_row(
                &format!(
                    "select {READ_COLUMNS} from cloud_children where parent_thread_id = ?1 and idempotency_key = ?2"
                ),
                params![parent_id, key],
                read,
            )
            .optional()
            .map(Option::flatten)
            .map_err(sql)
    }

    /// Forgets cloud child `id`. False when no row has that id.
    pub(crate) fn delete_cloud_child(&self, id: &str) -> Result<bool> {
        let deleted = self
            .db
            .execute("delete from cloud_children where id = ?1", [id])
            .map_err(sql)?;
        Ok(deleted > 0)
    }

    /// The parent read the child's result: its turn up to `seq`, and its end when `end`. Never moves back.
    pub(crate) fn set_cloud_delivered(&self, id: &str, seq: i64, end: bool) -> Result<()> {
        self.db
            .execute(
                "update cloud_children set delivered_seq = max(delivered_seq, ?2), delivered_end = delivered_end or ?3
                 where id = ?1",
                params![id, seq, end],
            )
            .map_err(sql)?;
        Ok(())
    }
}
