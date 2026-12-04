//! Each project's Memory choice (`crate::memory_sharing`). No row: the project shares, as by default.

use nexus_agent_memory::Sharing;
use rusqlite::{OptionalExtension, params};

use super::{Result, Store, sql};

pub(super) const SCHEMA: &str = "
create table if not exists project_memory_sharing (
  project_id text primary key,
  sharing text not null,
  chosen_at integer not null
);
";

impl Store {
    /// The project's Memory choice: shared unless the person chose this repository only. A stored value this build
    /// does not know (a newer build's) keeps notes to the repository: it never widens what the person chose.
    pub fn memory_sharing(&self, project_id: &str) -> Result<Sharing> {
        let stored: Option<String> = self
            .db
            .query_row(
                "select sharing from project_memory_sharing where project_id = ?1",
                [project_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)?;
        Ok(stored.map_or(Sharing::Shared, |value| {
            Sharing::parse(&value).unwrap_or(Sharing::Repository)
        }))
    }

    /// Keeps the person's choice.
    pub fn set_memory_sharing(&self, project_id: &str, sharing: Sharing) -> Result<()> {
        self.db
            .execute(
                "insert into project_memory_sharing (project_id, sharing, chosen_at) values (?1, ?2, ?3)
                 on conflict (project_id) do update set sharing = excluded.sharing, chosen_at = excluded.chosen_at",
                params![project_id, sharing.as_str(), crate::now_ms()],
            )
            .map_err(sql)?;
        Ok(())
    }

    /// Forgets it, with the project.
    pub(super) fn forget_memory_sharing(&self, project_id: &str) -> Result<()> {
        self.db
            .execute("delete from project_memory_sharing where project_id = ?1", [project_id])
            .map_err(sql)?;
        Ok(())
    }
}
