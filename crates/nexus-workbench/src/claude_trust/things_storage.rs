//! The person's answers about single things in each repository (`crate::claude_trust::allowed`).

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
         create table repository_trust_cloned (
           folder text primary key,
           remote text not null,
           scope text not null,
           number text not null,
           mark text not null,
           at integer not null
         );",
    )
}

impl Store {
    /// The answers about things in the repository's folder. "Keep off" in another copy of it counts here too.
    pub(crate) fn trust_answers(&self, repository: &Repository) -> Result<Answers> {
        let mut statement = self
            .db
            .prepare_cached(
                "select thing, allowed from repository_trust_things
                 where name = ?1 or (name = ?2 and allowed = 0)",
            )
            .map_err(sql)?;
        let rows = statement
            .query_map(params![repository.folder, repository.remote], |row| {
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

    /// Keeps one answer for each of `things`: a yes for the repository's folder, "keep off" for every copy. What is in one
    /// copy says nothing about what the same command runs in another.
    pub(crate) fn answer_things<'a>(
        &self,
        repository: &'a Repository,
        things: impl IntoIterator<Item = &'a str>,
        allowed: bool,
    ) -> Result<()> {
        let now = crate::now_ms();
        for thing in things.into_iter().filter(|thing| !thing.is_empty()) {
            // The newest word ends an earlier "keep off".
            self.db
                .execute(
                    "delete from repository_trust_things where name = ?1 and thing = ?2",
                    params![repository.remote, thing],
                )
                .map_err(sql)?;
            let everywhere = repository.remote.as_ref().filter(|_| !allowed);
            for name in [Some(&repository.folder), everywhere].into_iter().flatten() {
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
}

fn place(folder: &Path) -> String {
    let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    folder.display().to_string()
}
