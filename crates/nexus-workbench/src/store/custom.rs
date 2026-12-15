//! Local profile history stays outside the legacy thread, search and sync tables.

use super::{Connection, Result, Store, ThreadStatus, params, sql};
use crate::event::WbEvent;
use crate::local_acp::Start;
use rusqlite::{OptionalExtension, Row, Transaction, TransactionBehavior};
use uuid::Uuid;

pub(super) const SCHEMA: &str = "
create table if not exists custom_threads (
  id text primary key not null,
  scope text not null check(length(trim(scope))>0),
  installation blob not null check(length(installation)=16 and installation<>zeroblob(16)),
  owner blob not null check(length(owner)=16 and owner<>zeroblob(16)),
  profile text not null check(length(profile)>0),
  revision text not null check(length(revision)>0),
  native_id text check(length(native_id)>0),
  project_id text not null,
  title text not null,
  status text not null,
  unique(scope,installation,owner,profile,native_id)
);
create table if not exists custom_events (
  thread_id text not null,
  seq integer not null,
  at integer not null,
  body text not null,
  primary key(thread_id,seq)
);";

pub(super) fn initialize(db: &Connection) -> Result<()> {
    let tx = Transaction::new_unchecked(db, TransactionBehavior::Immediate).map_err(sql)?;
    let requires_native_id = tx
        .query_row(
            "select \"notnull\" from pragma_table_info('custom_threads') where name='native_id'",
            [],
            |row| row.get::<_, bool>(0),
        )
        .optional()
        .map_err(sql)?
        .unwrap_or(false);
    if requires_native_id {
        tx.execute_batch("alter table custom_threads rename to custom_threads_previous;")
            .map_err(sql)?;
    }
    tx.execute_batch(SCHEMA).map_err(sql)?;
    if requires_native_id {
        tx.execute_batch(
            "insert into custom_threads(id,scope,installation,owner,profile,revision,native_id,project_id,title,status)
             select id,scope,installation,owner,profile,revision,native_id,project_id,title,status
             from custom_threads_previous;
             drop table custom_threads_previous;",
        )
        .map_err(sql)?;
    }
    tx.commit().map_err(sql)
}

/// Construct this from the active workbench scope and trusted local account.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct HistoryScope {
    pub(super) workbench: String,
    pub(super) installation: Uuid,
    pub(super) user: Uuid,
}

impl HistoryScope {
    pub fn new(scope: &str, installation: Uuid, user: Uuid) -> Result<Self> {
        if scope.trim().is_empty() || installation.is_nil() || user.is_nil() {
            return Err("Local history requires a scope, installation and user.".into());
        }
        Ok(Self {
            workbench: scope.into(),
            installation,
            user,
        })
    }

    fn params<'a>(&'a self, id: &'a str) -> impl rusqlite::Params + 'a {
        (
            self.workbench.as_str(),
            self.installation.as_bytes(),
            self.user.as_bytes(),
            id,
        )
    }
}

#[derive(Debug)]
pub struct CustomThread {
    pub id: String,
    /// Keep unrecognized values readable and deletable. Validate them at the resume boundary.
    pub profile: String,
    pub revision: String,
    pub native_id: Option<String>,
    pub project_id: String,
    pub title: String,
    pub status: ThreadStatus,
    pub(crate) known_status: bool,
}

fn thread(row: &Row<'_>) -> rusqlite::Result<CustomThread> {
    let stored_status: String = row.get(6)?;
    let status = ThreadStatus::parse(&stored_status);
    Ok(CustomThread {
        id: row.get(0)?,
        profile: super::identity::display(row.get_ref(1)?),
        revision: super::identity::display(row.get_ref(2)?),
        native_id: row.get_ref(3)?.as_str().ok().map(str::to_owned),
        project_id: row.get(4)?,
        title: row.get(5)?,
        status,
        known_status: status.as_str() == stored_status,
    })
}

#[derive(Debug, PartialEq)]
pub enum CustomEventBody {
    Event(WbEvent),
    /// The original event remains stored at this sequence number.
    Gap,
}

#[derive(Debug)]
pub struct CustomEvent {
    pub seq: i64,
    pub at: i64,
    pub body: CustomEventBody,
}

impl Store {
    pub(crate) fn insert_custom(&self, start: &Start<'_>, project_id: &str, title: &str) -> Result<String> {
        let id = Uuid::now_v7().to_string();
        self.db.execute(
            "insert into custom_threads(id,scope,installation,owner,profile,revision,native_id,project_id,title,status)
             values(?1,?2,?3,?4,?5,?6,null,?7,?8,'starting')",
            params![
                id,
                start.scope.workbench,
                start.scope.installation.as_bytes(),
                start.scope.user.as_bytes(),
                start.profile.id().to_string(),
                start.profile.revision().to_string(),
                project_id,
                title
            ],
        )
        .map_err(sql)?;
        Ok(id)
    }

    pub(crate) fn custom_threads(&self, scope: &HistoryScope) -> Result<Vec<CustomThread>> {
        let mut stmt = self
            .db
            .prepare(
                "select id,profile,revision,native_id,project_id,title,status from custom_threads
             where scope=?1 and installation=?2 and owner=?3 order by id desc",
            )
            .map_err(sql)?;
        stmt.query_map(
            params![scope.workbench, scope.installation.as_bytes(), scope.user.as_bytes()],
            thread,
        )
        .map_err(sql)?
        .collect::<rusqlite::Result<_>>()
        .map_err(sql)
    }

    pub(crate) fn custom_thread(&self, scope: &HistoryScope, id: &str) -> Result<CustomThread> {
        self.db
            .query_row(
                "select id,profile,revision,native_id,project_id,title,status from custom_threads
             where scope=?1 and installation=?2 and owner=?3 and id=?4",
                scope.params(id),
                thread,
            )
            .optional()
            .map_err(sql)?
            .ok_or_else(|| "Unknown custom session.".into())
    }

    pub(crate) fn bind_custom_native(&self, scope: &HistoryScope, id: &str, native_id: &str) -> Result<()> {
        let changed = self
            .db
            .execute(
                "update custom_threads set native_id=?5
             where scope=?1 and installation=?2 and owner=?3 and id=?4 and status='starting' and native_id is null",
                params![
                    scope.workbench,
                    scope.installation.as_bytes(),
                    scope.user.as_bytes(),
                    id,
                    native_id
                ],
            )
            .map_err(sql)?;
        if changed != 1 {
            return Err("This custom start is no longer pending.".into());
        }
        Ok(())
    }

    /// Call after the local runner has exclusive ownership of recovery for this account.
    /// Recovery changes status only. Pending approvals remain in history and require a new request.
    pub(crate) fn recover_custom(&self, scope: &HistoryScope) -> Result<()> {
        self.db
            .execute(
                "update custom_threads set status='interrupted'
             where scope=?1 and installation=?2 and owner=?3 and status in ('starting','running','approval')",
                params![scope.workbench, scope.installation.as_bytes(), scope.user.as_bytes()],
            )
            .map_err(sql)?;
        Ok(())
    }

    /// Commit the normalized event and its resulting status together.
    pub(crate) fn append_custom(
        &self,
        scope: &HistoryScope,
        id: &str,
        at: i64,
        body: &WbEvent,
        status: ThreadStatus,
    ) -> Result<i64> {
        if !supported_event(body) {
            return Err("Custom session history does not accept usage or cost.".into());
        }
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate).map_err(sql)?;
        let saved = self.custom_thread(scope, id)?;
        if !saved.known_status || saved.status == ThreadStatus::Interrupted {
            return Err("This custom run was interrupted.".into());
        }
        let seq = tx
            .query_row(
                "insert into custom_events(thread_id,seq,at,body)
             select ?1,coalesce(max(seq),0)+1,?2,?3 from custom_events where thread_id=?1 returning seq",
                params![id, at, serde_json::to_string(body).map_err(sql)?],
                |row| row.get(0),
            )
            .map_err(sql)?;
        tx.execute(
            "update custom_threads set status=?2 where id=?1",
            params![id, status.as_str()],
        )
        .map_err(sql)?;
        tx.commit().map_err(sql)?;
        Ok(seq)
    }

    pub(crate) fn custom_events(&self, scope: &HistoryScope, id: &str) -> Result<Vec<CustomEvent>> {
        let mut stmt = self
            .db
            .prepare(
                "select e.seq,e.at,e.body from custom_threads t left join custom_events e on e.thread_id=t.id
             where t.scope=?1 and t.installation=?2 and t.owner=?3 and t.id=?4 order by e.seq",
            )
            .map_err(sql)?;
        let mut rows = stmt.query(scope.params(id)).map_err(sql)?;
        let Some(first) = rows.next().map_err(sql)? else {
            return Err("Unknown custom session.".into());
        };
        if first.get::<_, Option<i64>>(0).map_err(sql)?.is_none() {
            return Ok(Vec::new());
        }
        let mut events = vec![custom_event(first)?];
        while let Some(row) = rows.next().map_err(sql)? {
            events.push(custom_event(row)?);
        }
        Ok(events)
    }

    pub(crate) fn delete_custom(&self, scope: &HistoryScope, id: &str) -> Result<()> {
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate).map_err(sql)?;
        if self.custom_thread(scope, id)?.status.busy() {
            return Err("Stop this custom session before deleting its history.".into());
        }
        tx.execute("delete from custom_events where thread_id=?1", [id])
            .map_err(sql)?;
        tx.execute("delete from custom_threads where id=?1", [id])
            .map_err(sql)?;
        tx.commit().map_err(sql)
    }
}

fn custom_event(row: &Row<'_>) -> Result<CustomEvent> {
    let body = match row.get_ref(2).map_err(sql)? {
        rusqlite::types::ValueRef::Text(bytes) | rusqlite::types::ValueRef::Blob(bytes) => {
            match serde_json::from_slice(bytes) {
                Ok(event) if supported_event(&event) => CustomEventBody::Event(event),
                _ => CustomEventBody::Gap,
            }
        }
        _ => CustomEventBody::Gap,
    };
    Ok(CustomEvent {
        seq: row.get(0).map_err(sql)?,
        at: row.get(1).map_err(sql)?,
        body,
    })
}

fn supported_event(event: &WbEvent) -> bool {
    !matches!(
        event,
        WbEvent::Usage { .. } | WbEvent::TurnEnd { cost_usd: Some(_), .. }
    )
}
