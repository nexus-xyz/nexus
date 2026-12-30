//! The deletions Gateway still has to hear of: a session the person deleted here may have a copy there, from when Nexus
//! synced sessions. The rows are the ones that version wrote, so a deletion it could not send is not lost.

use rusqlite::params;

use super::{Store, sql};
use crate::Result;

/// Which copy of a session waits for its deletion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Copy {
    /// The sealed copy, by its sync id.
    Sealed(String),
    /// The copy Gateway's session server held for this computer, by its id there.
    Served(String),
}

/// One copy that waits, and the person whose copy it is (their id in Gateway).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub owner: String,
    pub copy: Copy,
}

impl Store {
    /// The copies in `scope` that wait for their deletion, whoever's they are. A served session counts once its session
    /// is gone from this computer.
    pub(crate) fn deleted_copies(&self, scope: &str) -> Result<Vec<Waiting>> {
        let mut statement = self
            .db
            .prepare(
                "select owner, 0, sync_id from session_sync_deletions where scope = ?1
                 union
                 select k.owner, 1, k.server_id from session_server_sessions k
                 where k.scope = ?1 and not exists (select 1 from threads t where t.id = k.local)
                 union
                 select owner, 1, server_id from session_server_old_copies where scope = ?1",
            )
            .map_err(sql)?;
        statement
            .query_map([scope], |row| {
                let id = row.get(2)?;
                Ok(Waiting {
                    owner: row.get(0)?,
                    copy: if row.get(1)? {
                        Copy::Served(id)
                    } else {
                        Copy::Sealed(id)
                    },
                })
            })
            .map_err(sql)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql)
    }

    /// Gateway no longer holds `waiting`: nothing is left to send for it.
    pub(crate) fn copy_deleted(&self, scope: &str, waiting: &Waiting) -> Result<()> {
        let statements: &[&str] = match &waiting.copy {
            Copy::Sealed(_) => &["delete from session_sync_deletions where scope = ?1 and owner = ?2 and sync_id = ?3"],
            Copy::Served(_) => &[
                "delete from session_server_sessions where scope = ?1 and owner = ?2 and server_id = ?3
                   and not exists (select 1 from threads t where t.id = local)",
                "delete from session_server_old_copies where scope = ?1 and owner = ?2 and server_id = ?3",
            ],
        };
        let (Copy::Sealed(id) | Copy::Served(id)) = &waiting.copy;
        for statement in statements {
            self.db
                .execute(statement, params![scope, waiting.owner, id])
                .map_err(sql)?;
        }
        Ok(())
    }
}
