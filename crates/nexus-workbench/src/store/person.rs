//! Whose each session is, in a table of its own. An app from before it ignores the table, and a session with no row
//! belongs to everyone in its organization, as before.
//!
//! The person comes from Gateway only ([`super::reach`]): `sign_in` holds the fingerprint of the sign-in that made the
//! session until Gateway has said whose that is.

use rusqlite::{Connection, OptionalExtension, params};

use super::{layout::Step, sql};
use crate::Result;
use crate::session_owner::{Maker, SessionOwner};

pub(super) const STEP: Step = Step {
    min_writer: 1,
    only_adds: true,
    run: |db| {
        db.execute_batch(TABLE)?;
        db.execute_batch(FILL)
    },
};

const TABLE: &str = "
create table session_people (
  thread_id text primary key,
  person text,
  sign_in text
);
create index session_people_sign_in on session_people (sign_in) where sign_in is not null;
";

/// Names the person of the sessions from before the table, where it is certain. A wrong name would hide a session from
/// the person whose it is, so any doubt leaves it without one.
///
/// 1. The person it was stored in Gateway for: that was set when the session was made.
/// 2. The person of its last run, in an organization where nobody else can have made it: each session there says who
///    ran it, Gateway named each of those sign-ins, and they and the sessions of 1 are all one person's.
///    Each organization is decided once: a check per session would grow with the square of their number.
const FILL: &str = "
insert into session_people (thread_id, person)
  select t.id, s.owner from threads t join session_sync_threads s on s.thread_id = t.id and s.scope = t.scope
  where t.scope not in ('', '|') and s.owner <> '';
insert or ignore into session_people (thread_id, person)
  select t.id, one.person from threads t join (
    select other.scope, min(ran.person) as person from threads other
      left join sign_in_people ran on ran.identity = other.owner_identity
      left join session_people made on made.thread_id = other.id
    where other.scope not in ('', '|')
    group by other.scope
    having count(ran.person) = count(*) and min(ran.person) <> '' and min(ran.person) = max(ran.person)
      and total(made.person <> ran.person) = 0
  ) one on one.scope = t.scope;
";

/// The columns that [`read`] takes, for a query over sessions with an `id`. `Store::THREAD_COLUMNS` ends with them.
pub(super) const COLUMNS: &str = "(select person from session_person where thread_id = id),
  (select sign_in from session_person where thread_id = id)";

/// Lets this connection read whose a session is, also in a file that has no table for it (yet).
pub(super) fn install(db: &Connection) -> Result<()> {
    let from = match SESSIONS.exists(db)? {
        true => "main.session_people",
        false => "(select null as thread_id, null as person, null as sign_in) where false",
    };
    db.execute_batch(&format!(
        "create temp view if not exists session_person as select thread_id, person, sign_in from {from};"
    ))
    .map_err(sql)
}

/// The owner in `scope`, from [`COLUMNS`] at `at`.
pub(super) fn read(scope: String, row: &rusqlite::Row, at: usize) -> rusqlite::Result<SessionOwner> {
    let maker = match (row.get(at)?, row.get(at + 1)?) {
        (Some(person), _) => Maker::Person(person),
        (None, Some(sign_in)) => Maker::SignIn(sign_in),
        (None, None) => Maker::Anyone,
    };
    Ok(SessionOwner::new(scope, maker))
}

/// A table of whose each thing of one kind is.
pub(super) struct People {
    table: &'static str,
    /// The column of the thing's own id.
    id: &'static str,
}

const SESSIONS: People = People {
    table: "session_people",
    id: "thread_id",
};

impl People {
    pub(super) const fn new(table: &'static str, id: &'static str) -> People {
        People { table, id }
    }

    pub(super) fn exists(&self, db: &Connection) -> Result<bool> {
        db.prepare_cached("select exists (select 1 from main.sqlite_master where type = 'table' and name = ?1)")
            .and_then(|mut query| query.query_row([self.table], |row| row.get(0)))
            .map_err(sql)
    }

    /// Keeps whose the new `id` is. Set once: nothing later changes it.
    pub(super) fn keep(&self, db: &Connection, id: &str, owner: &SessionOwner) -> Result<()> {
        let (person, sign_in) = match owner.maker() {
            Maker::Anyone => return Ok(()),
            Maker::Person(person) => (Some(person), None),
            Maker::SignIn(sign_in) => (None, Some(sign_in)),
        };
        if !self.exists(db)? {
            return Ok(());
        }
        let People { table, id: column } = self;
        db.execute(
            &format!("insert or ignore into {table} ({column}, person, sign_in) values (?1, ?2, ?3)"),
            params![id, person, sign_in],
        )
        .map_err(sql)?;
        // Gateway can name the sign-in between the start and here.
        let Some(sign_in) = sign_in else { return Ok(()) };
        let answer: Option<String> = db
            .query_row(
                "select person from sign_in_people where identity = ?1",
                [sign_in],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)?;
        match answer {
            Some(person) => self.named(db, sign_in, Some(person.as_str()).filter(|person| !person.is_empty())),
            None => Ok(()),
        }
    }

    fn named(&self, db: &Connection, sign_in: &str, person: Option<&str>) -> Result<()> {
        if !self.exists(db)? {
            return Ok(());
        }
        let table = self.table;
        let change = match person {
            Some(_) => format!("update {table} set person = ?2, sign_in = null where sign_in = ?1"),
            None => format!("delete from {table} where sign_in = ?1 and ?2 is null"),
        };
        db.execute(&change, params![sign_in, person]).map(drop).map_err(sql)
    }

    pub(super) fn forget(&self, db: &Connection, id: &str) -> Result<()> {
        if !self.exists(db)? {
            return Ok(());
        }
        let People { table, id: column } = self;
        db.execute(&format!("delete from {table} where {column} = ?1"), [id])
            .map(drop)
            .map_err(sql)
    }
}

/// Keeps whose the new session `id` is.
pub(super) fn keep(db: &Connection, id: &str, owner: &SessionOwner) -> Result<()> {
    SESSIONS.keep(db, id, owner)
}

/// Gateway said whose the sign-in is: what it made is that person's. None, no person's: it is everyone's.
pub(super) fn named(db: &Connection, sign_in: &str, person: Option<&str>) -> Result<()> {
    SESSIONS.named(db, sign_in, person)?;
    super::schedule_person::SCHEDULES.named(db, sign_in, person)
}

pub(super) fn forget(db: &Connection, id: &str) -> Result<()> {
    SESSIONS.forget(db, id)
}

/// The owner of session `id`. None: no such session.
pub(super) fn owner_of(db: &Connection, id: &str) -> Result<Option<SessionOwner>> {
    db.prepare_cached(&format!("select scope, {COLUMNS} from threads where id = ?1"))
        .map_err(sql)?
        .query_row([id], |row| read(row.get(0)?, row, 1))
        .optional()
        .map_err(sql)
}

#[cfg(test)]
#[path = "person_tests.rs"]
mod tests;
