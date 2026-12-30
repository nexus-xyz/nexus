//! The sites the person let the agent's browser use ([`crate::browser_routing::gate`]), in tables of their own: for a
//! session ("Allow for this session"), and for a project ("Always allow in this project"), by organization and sign-in
//! as the session start preferences are. An app from before them ignores the tables, and asks as before.

use rusqlite::{Connection, params};

use super::layout::Step;
use super::{Store, sql};
use crate::Result;

pub(super) const STEP: Step = Step {
    min_writer: 1,
    only_adds: true,
    run: |db| {
        db.execute_batch(
            "create table browser_session_sites (thread_id text not null, site text not null,
               primary key (thread_id, site));
             create table browser_project_sites (scope text not null, identity text not null,
               project_id text not null, site text not null, primary key (scope, identity, project_id, site));",
        )
    },
};

/// Who a project's site is kept for: the organization, the sign-in and the project.
pub(crate) struct ProjectKey<'a> {
    pub scope: &'a str,
    pub identity: &'a str,
    pub project: &'a str,
}

fn exists(db: &Connection) -> Result<bool> {
    db.prepare_cached(
        "select exists (select 1 from main.sqlite_master where type = 'table' and name = 'browser_project_sites')",
    )
    .and_then(|mut query| query.query_row([], |row| row.get(0)))
    .map_err(sql)
}

pub(super) fn forget_session(db: &Connection, thread: &str) -> Result<()> {
    if exists(db)? {
        db.execute("delete from browser_session_sites where thread_id = ?1", [thread])
            .map_err(sql)?;
    }
    Ok(())
}

pub(super) fn forget_project(db: &Connection, project: &str) -> Result<()> {
    if exists(db)? {
        db.execute("delete from browser_project_sites where project_id = ?1", [project])
            .map_err(sql)?;
    }
    Ok(())
}

/// Without the tables, nothing is kept: the browser asks each time.
fn missing() -> String {
    "This file of sessions can't keep the browser's sites yet.".into()
}

impl Store {
    /// Whether session `thread`, or its project for `key`, has a yes for `site`.
    pub(crate) fn browser_site_allowed(&self, thread: &str, key: &ProjectKey<'_>, site: &str) -> Result<bool> {
        if !exists(&self.db)? {
            return Ok(false);
        }
        self.db
            .query_row(
                "select exists (select 1 from browser_session_sites where thread_id = ?1 and site = ?2)
                    or exists (select 1 from browser_project_sites
                               where scope = ?3 and identity = ?4 and project_id = ?5 and site = ?2)",
                params![thread, site, key.scope, key.identity, key.project],
                |row| row.get(0),
            )
            .map_err(sql)
    }

    pub(crate) fn allow_browser_site_for_session(&self, thread: &str, site: &str) -> Result<()> {
        if !exists(&self.db)? {
            return Err(missing());
        }
        self.db
            .execute(
                "insert or ignore into browser_session_sites (thread_id, site) values (?1, ?2)",
                params![thread, site],
            )
            .map(drop)
            .map_err(sql)
    }

    pub(crate) fn allow_browser_site_for_project(&self, key: &ProjectKey<'_>, site: &str) -> Result<()> {
        if !exists(&self.db)? {
            return Err(missing());
        }
        self.db
            .execute(
                "insert or ignore into browser_project_sites (scope, identity, project_id, site)
                 values (?1, ?2, ?3, ?4)",
                params![key.scope, key.identity, key.project, site],
            )
            .map(drop)
            .map_err(sql)
    }

    /// Session `thread`'s sites end: its Stop.
    pub(crate) fn forget_browser_session_sites(&self, thread: &str) -> Result<()> {
        forget_session(&self.db, thread)
    }

    /// Every site of every session and project ends: "Clear website data". How many there were.
    pub(crate) fn forget_browser_sites(&self) -> Result<usize> {
        if !exists(&self.db)? {
            return Ok(0);
        }
        let sessions = self
            .db
            .execute("delete from browser_session_sites", [])
            .map_err(sql)?;
        let projects = self
            .db
            .execute("delete from browser_project_sites", [])
            .map_err(sql)?;
        Ok(sessions + projects)
    }
}
