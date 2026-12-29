//! The sessions that left the person's plan at its usage limit and go back at the reset, in a table of their own. An app
//! from before it ignores the table: there such a session stays on the organization's key.

use rusqlite::{Connection, OptionalExtension, params};

use super::layout::Step;
use super::{Reader, Store, account_is_pinned, sql};
use crate::event::{StoredEvent, WbEvent};
use crate::plan_then_key::PlanBack;
use crate::{Result, ThreadRecord};

pub(super) const STEP: Step = Step {
    min_writer: 1,
    only_adds: true,
    run: |db| db.execute_batch("create table plan_back (thread_id text primary key, body text not null);"),
};

fn exists(db: &Connection) -> Result<bool> {
    db.prepare_cached("select exists (select 1 from main.sqlite_master where type = 'table' and name = 'plan_back')")
        .and_then(|mut query| query.query_row([], |row| row.get(0)))
        .map_err(sql)
}

fn read(db: &Connection, id: &str) -> Result<Option<PlanBack>> {
    if !exists(db)? {
        return Ok(None);
    }
    let body: Option<String> = db
        .prepare_cached("select body from plan_back where thread_id = ?1")
        .and_then(|mut query| query.query_row([id], |row| row.get(0)).optional())
        .map_err(sql)?;
    Ok(body.and_then(|body| serde_json::from_str(&body).ok()))
}

pub(super) fn forget(db: &Connection, id: &str) -> Result<()> {
    if exists(db)? {
        db.execute("delete from plan_back where thread_id = ?1", [id])
            .map_err(sql)?;
    }
    Ok(())
}

fn write(db: &Connection, id: &str, back: &PlanBack) -> Result<()> {
    let body = serde_json::to_string(back).map_err(sql)?;
    db.execute(
        "insert or replace into plan_back (thread_id, body) values (?1, ?2)",
        params![id, body],
    )
    .map_err(sql)?;
    Ok(())
}

impl Reader {
    pub(crate) fn plan_back(&self, id: &str) -> Result<Option<PlanBack>> {
        self.with(|db| read(db, id))
    }
}

impl Store {
    pub(crate) fn plan_back(&self, id: &str) -> Result<Option<PlanBack>> {
        read(&self.db, id)
    }

    /// Whether this file can hold the way back to the plan. Without it no session leaves its plan.
    pub(crate) fn keeps_plan_back(&self) -> Result<bool> {
        exists(&self.db)
    }

    /// Saves who pays from now on, the way back and the line that says so, all or nothing. `back`: None ends the way
    /// back, and the session keeps the account it was on, picked or not.
    pub(crate) fn save_payer(
        &self,
        record: &ThreadRecord,
        back: Option<&PlanBack>,
        said: &WbEvent,
    ) -> Result<StoredEvent> {
        let id = &record.summary.id;
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        let pinned = match back {
            Some(_) => account_is_pinned(&tx, id)?,
            None => read(&tx, id)?.is_some_and(|was| was.pinned),
        };
        self.save_thread(record)?;
        forget(&tx, id)?;
        match back {
            Some(back) => write(&tx, id, &PlanBack { pinned, ..back.clone() })?,
            None => {
                tx.execute(
                    "update threads set account_pinned = ?2 where id = ?1",
                    params![id, pinned],
                )
                .map_err(sql)?;
            }
        }
        let stored = self.append(id, record.summary.updated_at, said)?;
        tx.commit().map_err(sql)?;
        Ok(stored)
    }

    pub(crate) fn save_plan_back(&self, id: &str, back: &PlanBack) -> Result<()> {
        write(&self.db, id, back)
    }

    pub(crate) fn forget_plan_back(&self, id: &str) -> Result<()> {
        forget(&self.db, id)
    }
}
