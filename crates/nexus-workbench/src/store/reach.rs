//! What decides whether another session may reach a session that is not running (`linked::messages`): the account of
//! its last signed-in run, the person that account signs in, and the session that took over its work after a handoff.

use rusqlite::{Connection, OptionalExtension, params};

use super::{Reader, Store, sql};
use crate::Result;
use crate::session_owner::{SessionOwner, Viewer};

/// The person behind each sign-in this computer has used (`deleted_copies.rs` asks Gateway once for each). `identity`
/// is a sign-in's fingerprint, never its token, and a new sign-in makes a new one. An empty `person`: the credential
/// is no person's.
pub(super) const SCHEMA: &str = "
create table if not exists sign_in_people (
  identity text primary key,
  person text not null
);
";

/// The sign-ins an earlier version ran sessions under. That version named no person for them, and their tokens may be
/// gone, so Gateway never will. It went by whom it had synced a session for, and for these sign-ins so does this one.
const EARLIER: &str = "
begin immediate;
create table if not exists sign_ins_earlier (identity text primary key);
insert or ignore into sign_ins_earlier select distinct owner_identity from threads where owner_identity is not null;
commit;
";

/// Fills [`EARLIER`] once, at this version's first start on a store.
pub(super) fn keep_earlier_sign_ins(db: &Connection) -> Result<()> {
    let kept: bool = db
        .query_row(
            "select count(*) from sqlite_master where name = 'sign_ins_earlier'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .map_err(sql)?
        > 0;
    if kept {
        return Ok(());
    }
    db.execute_batch(EARLIER).map_err(|error| {
        let _ = db.execute_batch("rollback");
        sql(error)
    })
}

impl Store {
    /// The sign-in `identity` is `person`'s, by their id in Gateway. None: no person's.
    pub(crate) fn set_sign_in_person(&self, identity: &str, person: Option<&str>) -> Result<()> {
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        tx.execute(
            "insert or replace into sign_in_people (identity, person) values (?1, ?2)",
            params![identity, person.unwrap_or_default()],
        )
        .map_err(sql)?;
        super::person::named(&tx, identity, person)?;
        tx.commit().map_err(sql)
    }

    /// Session `id`'s run started under `identity`: it keeps that account once the run ends.
    pub(crate) fn set_owner_identity(&self, id: &str, identity: &str) -> Result<()> {
        self.db
            .execute(
                "update threads set owner_identity = ?2 where id = ?1",
                params![id, identity],
            )
            .map(drop)
            .map_err(sql)
    }
}

impl Reader {
    /// The person the sign-in `identity` is of: None while Gateway has not said, Some(None) when it is no person's.
    pub(crate) fn sign_in_person(&self, identity: &str) -> Result<Option<Option<String>>> {
        self.with(|db| {
            db.query_row(
                "select nullif(person, '') from sign_in_people where identity = ?1",
                [identity],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)
        })
    }

    /// Who is signed in with the credential of this fingerprint ([`crate::session_choice::sign_in_identity`]). None:
    /// nobody is.
    pub fn viewer(&self, sign_in: Option<&str>) -> Viewer {
        let Some(sign_in) = sign_in else {
            return Viewer::Nobody;
        };
        match self.sign_in_person(sign_in) {
            Ok(Some(Some(person))) => Viewer::Person(person),
            Ok(Some(None)) => Viewer::Nobody,
            Ok(None) | Err(_) => Viewer::Unnamed(sign_in.to_owned()),
        }
    }

    /// Whether `viewer` sees a session of `owner`, in the viewer's own organization.
    pub fn sees(&self, viewer: &Viewer, owner: &SessionOwner) -> bool {
        let named = |sign_in: &str| self.sign_in_person(sign_in).ok().flatten().flatten();
        viewer.sees(owner.maker(), named)
    }

    /// Whether sign-ins of more than one person were named on this computer.
    pub(crate) fn several_people(&self) -> Result<bool> {
        self.with(|db| {
            let people = "select count(distinct person) > 1 from sign_in_people where person <> ''";
            db.query_row(people, [], |row| row.get(0)).map_err(sql)
        })
    }

    /// Whether an earlier version ran sessions under the sign-in `identity`, before anyone asked whose it is.
    pub(crate) fn earlier_sign_in(&self, identity: &str) -> Result<bool> {
        self.with(|db| {
            db.query_row(
                "select exists(select 1 from sign_ins_earlier where identity = ?1)",
                [identity],
                |row| row.get(0),
            )
            .map_err(sql)
        })
    }

    /// The person an earlier version stored session `id` in Gateway for, by their id there.
    pub(crate) fn synced_owner(&self, id: &str, scope: &str) -> Result<Option<String>> {
        self.with(|db| {
            db.query_row(
                "select owner from session_sync_threads where thread_id = ?1 and scope = ?2",
                [id, scope],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)
        })
    }

    /// The account of session `id`'s last signed-in run in `scope`. None for a session that never ran signed in, or
    /// ran before Nexus kept it.
    pub(crate) fn owner_identity(&self, id: &str, scope: &str) -> Result<Option<String>> {
        self.with(|db| {
            db.query_row(
                "select owner_identity from threads where id = ?1 and scope = ?2",
                [id, scope],
                |row| row.get(0),
            )
            .optional()
            .map(Option::flatten)
            .map_err(sql)
        })
    }

    /// The session in `scope` that carries on session `id`'s work: the nearest one not archived down its chain of
    /// handoffs.
    pub(crate) fn successor(&self, id: &str, scope: &str) -> Result<Option<String>> {
        self.with(|db| {
            db.query_row(
                "with recursive chain(id, archived, depth) as (
                   select id, archived, 1 from threads
                   where scope = ?2 and json_extract(handoff_from, '$.threadId') = ?1
                   union all
                   select t.id, t.archived, c.depth + 1 from threads t
                   join chain c on json_extract(t.handoff_from, '$.threadId') = c.id
                   where t.scope = ?2 and c.depth < 32
                 )
                 select id from chain where archived = 0 order by depth limit 1",
                [id, scope],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::HandoffFrom;

    #[test]
    fn a_chain_of_handoffs_ends_at_the_session_still_open() -> Result<()> {
        let store = Store::in_memory()?;
        let reader = store.reader();
        for (n, archived) in [true, true, false].into_iter().enumerate() {
            let mut record = crate::store::tests::record(&format!("t_{n}"), "s");
            record.summary.archived = archived;
            record.summary.handoff_from = n.checked_sub(1).map(|from| HandoffFrom {
                thread_id: format!("t_{from}"),
                title: String::new(),
                agent: record.summary.agent,
            });
            store.insert_thread(&record)?;
        }
        assert_eq!(
            reader.successor("t_0", "s")?.as_deref(),
            Some("t_2"),
            "past the archived t_1"
        );
        assert_eq!(reader.successor("t_0", "other")?, None, "never across scopes");
        assert_eq!(reader.successor("t_2", "s")?, None);
        assert_eq!(reader.owner_identity("t_0", "s")?, None, "no run stored one");
        store.set_owner_identity("t_0", "person-a")?;
        assert_eq!(reader.owner_identity("t_0", "s")?.as_deref(), Some("person-a"));
        assert_eq!(reader.owner_identity("t_0", "other")?, None);
        Ok(())
    }
}
