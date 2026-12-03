//! The cloud children of each session: one row per child that Gateway runs ([`super::CloudChild`]).

use rusqlite::{OptionalExtension, params};

use super::{Result, Store, sql};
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
  unique (parent_thread_id, idempotency_key)
);
create index if not exists cloud_children_parent on cloud_children (parent_thread_id, created_at);
";

const COLUMNS: &str = "id, parent_thread_id, idempotency_key, title, agent, model, repo, depth, created_at";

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
    }))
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
                "select {COLUMNS} from cloud_children where parent_thread_id = ?1 order by created_at, id"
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
                &format!("select {COLUMNS} from cloud_children where parent_thread_id = ?1 and idempotency_key = ?2"),
                params![parent_id, key],
                read,
            )
            .optional()
            .map(Option::flatten)
            .map_err(sql)
    }
}
