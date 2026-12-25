//! The person's answers about single things in each repository (`crate::claude_trust::allowed`).

use std::collections::BTreeSet;
use std::path::Path;

use rusqlite::params;

use super::{Result, Store, sql};
use crate::claude_trust::allowed::Answers;
use crate::claude_trust::repository::Repository;

/// The step that keeps what is allowed (`store::layout::STEPS`).
pub(super) fn kept_things(db: &rusqlite::Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "create table repository_trust_things (
           name text not null,
           thing text not null,
           allowed integer not null,
           answered_at integer not null,
           primary key (name, thing)
         );
         create table repository_trust_adopted (
           name text primary key,
           at integer not null
         );
         create table repository_trust_proven (
           name text primary key,
           remote text not null,
           at integer not null
         );",
    )
}

impl Store {
    /// The answers about things under the repository's names. "Keep off" under either wins.
    pub(crate) fn trust_answers(&self, repository: &Repository) -> Result<Answers> {
        let mut statement = self
            .db
            .prepare_cached("select thing, allowed from repository_trust_things where name = ?1 or name = ?2")
            .map_err(sql)?;
        let rows = statement
            .query_map([&repository.folder, repository.name()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
            })
            .map_err(sql)?;
        let mut answers = Answers::new();
        for row in rows {
            let (thing, allowed) = row.map_err(sql)?;
            let both = answers.get(&thing).is_none_or(|other| *other) && allowed;
            answers.insert(thing, both);
        }
        Ok(answers)
    }

    /// The things that have a yes in this very folder, and not only in another copy.
    pub(crate) fn things_allowed_here(&self, repository: &Repository) -> Result<BTreeSet<String>> {
        let mut statement = self
            .db
            .prepare_cached("select thing from repository_trust_things where name = ?1 and allowed = 1")
            .map_err(sql)?;
        let things = statement
            .query_map([&repository.folder], |row| row.get(0))
            .map_err(sql)?;
        things.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    /// Keeps one answer for each of `things`, in every copy of the repository.
    pub(crate) fn answer_things<'a>(
        &self,
        repository: &'a Repository,
        things: impl IntoIterator<Item = &'a str>,
        allowed: bool,
    ) -> Result<()> {
        let names = [Some(&repository.folder), repository.remote.as_ref()];
        self.keep_things(names.into_iter().flatten(), things, allowed)
    }

    /// Allows `things` in this folder and its worktrees only: what is in one copy says nothing about the others.
    pub(crate) fn allow_things_here<'a>(
        &self,
        repository: &'a Repository,
        things: impl IntoIterator<Item = &'a str>,
    ) -> Result<()> {
        self.keep_things([&repository.folder].into_iter(), things, true)
    }

    fn keep_things<'a>(
        &self,
        names: impl Iterator<Item = &'a String> + Clone,
        things: impl IntoIterator<Item = &'a str>,
        allowed: bool,
    ) -> Result<()> {
        let now = crate::now_ms();
        for thing in things.into_iter().filter(|thing| !thing.is_empty()) {
            for name in names.clone() {
                self.db
                    .execute(
                        "insert or replace into repository_trust_things (name, thing, allowed, answered_at)
                         values (?1, ?2, ?3, ?4)",
                        params![name, thing, allowed, now],
                    )
                    .map_err(sql)?;
            }
        }
        Ok(())
    }

    /// Runs `keep` so that all it writes stays, or nothing when it fails.
    pub(crate) fn at_once(&self, keep: impl FnOnce() -> Result<()>) -> Result<()> {
        let transaction = self.db.unchecked_transaction().map_err(sql)?;
        keep()?;
        transaction.commit().map_err(sql)
    }

    /// Whether the things of the project at `root` were taken in with the person's yes
    /// ([`crate::claude_trust::allowed::adopt`]).
    pub(crate) fn adopted(&self, root: &Path) -> Result<bool> {
        self.db
            .query_row(
                "select exists (select 1 from repository_trust_adopted where name = ?1)",
                [place(root)],
                |row| row.get(0),
            )
            .map_err(sql)
    }

    pub(crate) fn set_adopted(&self, root: &Path) -> Result<()> {
        self.db
            .execute(
                "insert or replace into repository_trust_adopted (name, at) values (?1, ?2)",
                params![place(root), crate::now_ms()],
            )
            .map(drop)
            .map_err(sql)
    }

    /// Whether the checkout at `top` was once the main branch of `remote`, file by file
    /// ([`crate::claude_trust::main_branch::is_copy`]).
    pub(crate) fn proven(&self, top: &Path, remote: &str) -> Result<bool> {
        self.db
            .query_row(
                "select exists (select 1 from repository_trust_proven where name = ?1 and remote = ?2)",
                [place(top).as_str(), remote],
                |row| row.get(0),
            )
            .map_err(sql)
    }

    pub(crate) fn set_proven(&self, top: &Path, remote: &str) -> Result<()> {
        self.db
            .execute(
                "insert or replace into repository_trust_proven (name, remote, at) values (?1, ?2, ?3)",
                params![place(top), remote, crate::now_ms()],
            )
            .map(drop)
            .map_err(sql)
    }
}

fn place(folder: &Path) -> String {
    let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    folder.display().to_string()
}
