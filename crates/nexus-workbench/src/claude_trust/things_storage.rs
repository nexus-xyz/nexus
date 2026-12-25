//! The person's answers about single things in each repository (`crate::claude_trust::allowed`).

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

    /// Keeps one answer for each of `things`, in every copy of the repository.
    pub(crate) fn answer_things<'a>(
        &self,
        repository: &Repository,
        things: impl IntoIterator<Item = &'a str>,
        allowed: bool,
    ) -> Result<()> {
        let now = crate::now_ms();
        for thing in things.into_iter().filter(|thing| !thing.is_empty()) {
            for name in [Some(&repository.folder), repository.remote.as_ref()]
                .into_iter()
                .flatten()
            {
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

    /// Whether the folder's things were taken in with the person's yes ([`crate::claude_trust::allowed::adopt`]).
    pub(crate) fn adopted(&self, repository: &Repository) -> Result<bool> {
        self.db
            .query_row(
                "select exists (select 1 from repository_trust_adopted where name = ?1)",
                [&repository.folder],
                |row| row.get(0),
            )
            .map_err(sql)
    }

    pub(crate) fn set_adopted(&self, repository: &Repository) -> Result<()> {
        self.db
            .execute(
                "insert or replace into repository_trust_adopted (name, at) values (?1, ?2)",
                params![repository.folder, crate::now_ms()],
            )
            .map(drop)
            .map_err(sql)
    }
}
