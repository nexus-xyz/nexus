//! The person's answer about each repository's own settings (`crate::claude_trust`), and the repositories of the
//! organization's projects. No row: never asked.
//!
//! An answer is kept under both names of its repository ([`Repository`]), so that it outlives the project.
//! `project_claude_trust` has the answers from before that, one for each project, and an older Nexus app on this
//! computer still writes there. They are carried over once each, and a "Don't trust" among them wins.
//!
//! A folder says itself which remote it has. So a yes found by the remote is weaker than one for the folder
//! ([`Store::trusted_here`]): it lets the text load, and no more.

use rusqlite::{Connection, OptionalExtension, params};

use super::{Result, Store, sql};
use crate::claude_trust::repository::Repository;

pub(super) const SCHEMA: &str = "
create table if not exists project_claude_trust (
  project_id text primary key,
  trusted integer not null,
  answered_at integer not null
);
";

/// How long the organization's list counts while Gateway cannot be asked again.
const LIST_COUNTS_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// The step that keeps answers by repository (`layout::STEPS`).
pub(super) fn by_repository(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "create table repository_trust (
           name text primary key,
           remote text,
           trusted integer not null,
           answered_at integer not null
         );
         create table repository_trust_carried (
           project_id text primary key,
           answered_at integer not null
         );
         create table organization_repositories (
           scope text not null,
           name text not null,
           primary key (scope, name)
         );
         create table organization_repositories_read (
           scope text primary key,
           read_at integer not null
         );",
    )
}

impl Store {
    /// The answer for the project's repository, in the organization of `scope`; None when nobody answered. A
    /// repository of one of that organization's projects is trusted with no answer.
    pub fn claude_trust(&self, project_id: &str, scope: &str) -> Result<Option<bool>> {
        self.carry_trust_over()?;
        match self.project_folder(project_id)? {
            Some(folder) => self.repository_trust(&Repository::of(folder.as_ref()), scope),
            None => Ok(None),
        }
    }

    /// The person's own answer, for the project's repository.
    pub(crate) fn claude_trust_answer(&self, project_id: &str) -> Result<Option<bool>> {
        self.claude_trust(project_id, "")
    }

    /// Whether the person answered yes for this folder, or one of its worktrees, while it had the remote it has now.
    pub(crate) fn trusted_here(&self, repository: &Repository) -> Result<bool> {
        let here = self
            .answer_row(&repository.folder)?
            .is_some_and(|(trusted, remote)| trusted && (remote.is_none() || remote == repository.remote));
        Ok(here && self.repository_answer(repository)? == Some(true))
    }

    /// Whether the person answered yes in this very project, and not only in another copy of its repository.
    pub(crate) fn trusted_itself(&self, project_id: &str, repository: &Repository) -> Result<bool> {
        let own: bool = self
            .db
            .query_row(
                "select exists (select 1 from project_claude_trust where project_id = ?1 and trusted = 1)",
                [project_id],
                |row| row.get(0),
            )
            .map_err(sql)?;
        Ok(own && self.trusted_here(repository)?)
    }

    fn repository_trust(&self, repository: &Repository, scope: &str) -> Result<Option<bool>> {
        if let Some(answer) = self.repository_answer(repository)? {
            return Ok(Some(answer));
        }
        Ok(self.of_organization(repository, scope)?.then_some(true))
    }

    /// Whether the person trusts what the repository's remote says: they trusted the project while it had this remote,
    /// or it is the organization's. An agent can change a folder's remote, so a yes for the folder is not enough.
    pub(crate) fn remote_trusted(&self, repository: &Repository, scope: &str) -> Result<bool> {
        let Some(remote) = &repository.remote else {
            return Ok(false);
        };
        let answered: bool = self
            .db
            .query_row(
                "select exists (select 1 from repository_trust where name = ?1 and trusted = 1)",
                [remote],
                |row| row.get(0),
            )
            .map_err(sql)?;
        Ok(answered || self.of_organization(repository, scope)?)
    }

    fn of_organization(&self, repository: &Repository, scope: &str) -> Result<bool> {
        let Some(remote) = &repository.remote else {
            return Ok(false);
        };
        self.db
            .query_row(
                "select exists (select 1 from organization_repositories r
                   join organization_repositories_read o on o.scope = r.scope
                 where r.scope = ?1 and r.name = ?2 and o.read_at > ?3)",
                params![scope, remote, crate::now_ms() - LIST_COUNTS_MS],
                |row| row.get(0),
            )
            .map_err(sql)
    }

    /// "Don't trust" under either name wins. A yes for the folder counts only while the folder has the remote it had. A
    /// folder that had none may get one: the person published their project.
    fn repository_answer(&self, repository: &Repository) -> Result<Option<bool>> {
        let by_folder = self.answer_row(&repository.folder)?;
        let by_remote = repository.remote.as_deref().map(|remote| self.answer_row(remote));
        let by_remote = by_remote.transpose()?.flatten();
        let answers = [by_folder, by_remote];
        if answers.iter().flatten().any(|(trusted, _)| !trusted) {
            return Ok(Some(false));
        }
        let yes = answers
            .into_iter()
            .flatten()
            .any(|(_, remote)| remote.is_none() || remote == repository.remote);
        Ok(yes.then_some(true))
    }

    /// The answer under one name, and the remote that the folder had then.
    fn answer_row(&self, name: &str) -> Result<Option<(bool, Option<String>)>> {
        self.db
            .query_row(
                "select trusted, remote from repository_trust where name = ?1",
                [name],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(sql)
    }

    /// Keeps the person's answer for the project's repository, in every copy of it.
    pub fn set_claude_trust(&self, project_id: &str, trusted: bool) -> Result<()> {
        self.carry_trust_over()?;
        let now = crate::now_ms();
        if let Some(folder) = self.project_folder(project_id)? {
            self.answer_repository(&Repository::of(folder.as_ref()), trusted, now)?;
        }
        // For an older app that shares this file.
        self.db
            .execute(
                "insert into project_claude_trust (project_id, trusted, answered_at) values (?1, ?2, ?3)
                 on conflict (project_id) do update set trusted = excluded.trusted, answered_at = excluded.answered_at",
                params![project_id, trusted, now],
            )
            .map_err(sql)?;
        self.trust_carried(project_id, now)
    }

    fn answer_repository(&self, repository: &Repository, trusted: bool, at: i64) -> Result<()> {
        let names = [Some(&repository.folder), repository.remote.as_ref()];
        for name in names.into_iter().flatten() {
            self.db
                .execute(
                    "insert into repository_trust (name, remote, trusted, answered_at) values (?1, ?2, ?3, ?4)
                     on conflict (name) do update set
                       remote = excluded.remote, trusted = excluded.trusted, answered_at = excluded.answered_at",
                    params![name, repository.remote, trusted, at],
                )
                .map_err(sql)?;
        }
        // The other copies that were answered on their own. A no of theirs ends with this yes, but it is no yes for them.
        let others = match trusted {
            true => "delete from repository_trust where remote = ?1 and trusted = 0",
            false => "update repository_trust set trusted = 0 where remote = ?1",
        };
        self.db.execute(others, [&repository.remote]).map_err(sql)?;
        Ok(())
    }

    /// An answer as an app from before the answers by repository keeps it.
    #[cfg(test)]
    pub(crate) fn old_trust_answer(&self, project_id: &str, trusted: bool, at: i64) {
        let sql = "insert or replace into project_claude_trust (project_id, trusted, answered_at) values (?1, ?2, ?3)";
        self.db.execute(sql, params![project_id, trusted, at]).expect("saved");
    }

    fn trust_carried(&self, project_id: &str, answered_at: i64) -> Result<()> {
        self.db
            .execute(
                "insert or replace into repository_trust_carried (project_id, answered_at) values (?1, ?2)",
                params![project_id, answered_at],
            )
            .map(drop)
            .map_err(sql)
    }

    fn project_folder(&self, project_id: &str) -> Result<Option<String>> {
        self.db
            .query_row("select path from projects where id = ?1", [project_id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(sql)
    }

    /// Gives each project's answer that its repository does not know yet to the repository.
    fn carry_trust_over(&self) -> Result<()> {
        let mut statement = self
            .db
            .prepare_cached(
                "select t.project_id, t.trusted, t.answered_at, p.path, c.project_id is not null
                 from project_claude_trust t
                 join projects p on p.id = t.project_id
                 left join repository_trust_carried c on c.project_id = t.project_id
                 where c.answered_at is not t.answered_at
                 order by t.answered_at",
            )
            .map_err(sql)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, bool>(4)?,
                ))
            })
            .map_err(sql)?;
        let rows = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(sql)?;
        for (project, trusted, at, path, again) in rows {
            let repository = Repository::of(path.as_ref());
            // An answer in an older app after the first one is the person's newest word. A first one gives way to an
            // earlier "Don't trust" of another copy.
            let refused = !again && self.repository_answer(&repository)? == Some(false);
            if !(trusted && refused) {
                self.answer_repository(&repository, trusted, at)?;
            }
            self.trust_carried(&project, at)?;
        }
        Ok(())
    }

    /// Forgets the project's own row. Its repository keeps the answer.
    pub(super) fn forget_claude_trust(&self, project_id: &str) -> Result<()> {
        self.carry_trust_over()?;
        for table in ["project_claude_trust", "repository_trust_carried"] {
            self.db
                .execute(&format!("delete from {table} where project_id = ?1"), [project_id])
                .map_err(sql)?;
        }
        Ok(())
    }

    /// When the repositories of `scope`'s projects were last read.
    pub(crate) fn organization_repositories_read(&self, scope: &str) -> Result<Option<i64>> {
        self.db
            .query_row(
                "select read_at from organization_repositories_read where scope = ?1",
                [scope],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)
    }

    /// Replaces the repositories of `scope`'s projects.
    pub(crate) fn set_organization_repositories(&self, scope: &str, names: &[String]) -> Result<()> {
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        tx.execute("delete from organization_repositories where scope = ?1", [scope])
            .map_err(sql)?;
        for name in names {
            tx.execute(
                "insert or ignore into organization_repositories (scope, name) values (?1, ?2)",
                [scope, name],
            )
            .map_err(sql)?;
        }
        tx.execute(
            "insert or replace into organization_repositories_read (scope, read_at) values (?1, ?2)",
            params![scope, crate::now_ms()],
        )
        .map_err(sql)?;
        tx.commit().map_err(sql)
    }
}

#[cfg(test)]
#[path = "storage_tests.rs"]
mod tests;
