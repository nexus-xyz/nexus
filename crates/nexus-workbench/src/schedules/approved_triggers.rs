//! The local bot triggers the person turned on from an agent's card, with what they approved
//! ([`crate::schedules::approval::Approved`]). The local runner reads it before it starts a run of an agent's trigger
//! ([`crate::schedules::local_bots`]): a trigger or bot that no longer matches runs nothing, and is turned off. Part of
//! the store (`store.rs` mounts it), which owns the connection.

use rusqlite::{OptionalExtension, params};

use super::layout::Step;
use super::{Result, Store, sql};
use crate::schedules::approval::Approved;

/// The store layout step that adds the table (`store/layout.rs`, layout 5). Older apps go on without it. Without the
/// table, no approval reads, so the runner starts no run of an agent's trigger.
pub(super) const STEP: Step = Step {
    min_writer: 1,
    only_adds: true,
    run: |db| {
        db.execute_batch(
            "create table approved_bot_triggers (
               trigger_ref text primary key,
               scope text not null,
               body text not null
             );",
        )
    },
};

impl Store {
    /// Keeps that the person approved trigger `trigger_ref` (`<bot id>/<trigger id>`) of `scope` as `approved`.
    pub(crate) fn approve_trigger(&self, scope: &str, trigger_ref: &str, approved: &Approved) -> Result<()> {
        let body = serde_json::to_string(approved).map_err(sql)?;
        self.db
            .execute(
                "insert into approved_bot_triggers (trigger_ref, scope, body) values (?1, ?2, ?3)
                 on conflict (trigger_ref) do update set scope = excluded.scope, body = excluded.body",
                params![trigger_ref, scope, body],
            )
            .map_err(sql)?;
        Ok(())
    }

    /// What the person approved for trigger `trigger_ref` in `scope`. None: never approved here, or it does not read.
    pub(crate) fn approved_trigger(&self, scope: &str, trigger_ref: &str) -> Result<Option<Approved>> {
        let body: Option<String> = self
            .db
            .query_row(
                "select body from approved_bot_triggers where trigger_ref = ?1 and scope = ?2",
                params![trigger_ref, scope],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)?;
        Ok(body.and_then(|body| serde_json::from_str(&body).ok()))
    }

    /// Forgets the approval of trigger `trigger_ref`: it was refused, turned off or deleted.
    pub(crate) fn forget_approved_trigger(&self, trigger_ref: &str) -> Result<()> {
        self.db
            .execute(
                "delete from approved_bot_triggers where trigger_ref = ?1",
                [trigger_ref],
            )
            .map_err(sql)?;
        Ok(())
    }
}
