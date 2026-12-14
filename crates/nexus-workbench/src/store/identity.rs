//! Keep unknown rows and bindings intact for builds that understand them.
use super::{Connection, Reader, Result, SessionAgent, Via, sql};
use rusqlite::functions::FunctionFlags;

pub(super) fn install(db: &Connection) -> Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_INNOCUOUS;
    db.create_scalar_function("known_identity", 2, flags, |ctx| {
        Ok(ctx.get_raw(0).as_str().ok().and_then(SessionAgent::parse).is_some()
            && ctx.get_raw(1).as_str().ok().and_then(Via::parse).is_some())
    })
    .map_err(sql)?;
    db.create_scalar_function("can_sync", 1, flags, |ctx| {
        Ok(ctx
            .get_raw(0)
            .as_str()
            .ok()
            .and_then(SessionAgent::parse)
            .is_some_and(crate::session_sync::syncs))
    })
    .map_err(sql)?;
    db.execute_batch(
        "create temp view if not exists known_threads as select * from main.threads where known_identity(agent, via);
        create temp view if not exists eligible_bindings as select s.* from main.session_sync_threads s
        join known_threads t on t.id=s.thread_id and t.scope=s.scope;",
    )
    .map_err(sql)
}

pub(super) fn unknown(agent: &str, via: &str) -> rusqlite::Error {
    rusqlite::Error::UserFunctionError(format!("Unknown session identity (agent {agent:?}, route {via:?}).").into())
}

/// Display only. No native session id or credentials are available here.
#[derive(Debug)]
pub struct UnknownThread {
    pub id: String,
    pub title: String,
    pub agent: String,
    pub via: String,
}

impl Reader {
    pub fn unknown_threads(&self, scope: &str) -> Result<Vec<UnknownThread>> {
        self.with(|db| {
            let mut stmt = db
                .prepare(
                    "select id,title,
                    case when typeof(agent)='text' then agent else quote(agent) end,
                    case when typeof(via)='text' then via else quote(via) end from threads
                where scope=?1 and not known_identity(agent,via) order by updated_at desc",
                )
                .map_err(sql)?;
            stmt.query_map([scope], |row| {
                Ok(UnknownThread {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    agent: row.get(2)?,
                    via: row.get(3)?,
                })
            })
            .map_err(sql)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql)
        })
    }
}
