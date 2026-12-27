//! Whose each schedule is, in a table of its own, by the rule of a session ([`super::person`]): set when it is made, and
//! no save changes it. An app from before it ignores the table, and a schedule with no row is everyone's in its
//! organization.

use super::layout::Step;
use super::person::{self, People};
use super::{Store, sql};
use crate::Result;
use crate::schedules::Schedule;
use crate::session_owner::SessionOwner;

pub(super) const SCHEDULES: People = People::new("schedule_people", "schedule_id");

pub(super) const STEP: Step = Step {
    min_writer: 1,
    only_adds: true,
    run: |db| {
        db.execute_batch(TABLE)?;
        db.execute_batch(FILL)
    },
};

const TABLE: &str = "
create table schedule_people (
  schedule_id text primary key,
  person text,
  sign_in text
);
";

/// Names the person of the schedules from before the table, where nobody else can have made them: every session of the
/// organization and every schedule's last save is of one person that Gateway named. Any doubt leaves them without one.
const FILL: &str = "
insert into schedule_people (schedule_id, person)
  select s.id, one.person from schedules s join (
    select scope, min(person) as person from (
      select t.scope, made.person from threads t join session_people made on made.thread_id = t.id
        where made.person is not null
      union all
      select t.scope, coalesce(ran.person, '') from threads t
        left join session_people made on made.thread_id = t.id
        left join sign_in_people ran on ran.identity = t.owner_identity
        where t.owner_identity is not null or made.person is null
      union all
      select saved.scope, coalesce(kept.person, '') from schedules saved
        left join sign_in_people kept
          on kept.identity = case when json_valid(saved.body) then json_extract(saved.body, '$.keptBy') end
    )
    where scope not in ('', '|')
    group by scope
    having min(person) <> '' and min(person) = max(person)
  ) one on one.scope = s.scope;
";

/// A schedule as the store has it, and whose it is.
pub type Owned = (SessionOwner, Schedule);

impl Store {
    /// The schedules that `filter`, a condition on `?1`, picks.
    pub(super) fn read_schedules(&self, filter: &str, value: &str) -> Result<Vec<Owned>> {
        let (columns, people) = match SCHEDULES.exists(&self.db)? {
            true => (
                "p.person, p.sign_in",
                "left join schedule_people p on p.schedule_id = s.id",
            ),
            false => ("null, null", ""),
        };
        let query =
            format!("select s.scope, {columns}, s.id, s.project_id, s.body from schedules s {people} where {filter}");
        let mut statement = self.db.prepare_cached(&query).map_err(sql)?;
        let rows = statement
            .query_map([value], |row| {
                let (id, project, body): (String, String, String) = (row.get(3)?, row.get(4)?, row.get(5)?);
                let owner = person::read(row.get(0)?, row, 1)?;
                Ok((owner, crate::schedules::newer::read(&id, &project, &body)))
            })
            .map_err(sql)?;
        rows.collect::<rusqlite::Result<_>>().map_err(sql)
    }

    /// Saves a new schedule, with whose it is.
    pub(crate) fn add_schedule(&self, owner: &SessionOwner, schedule: &Schedule) -> Result<()> {
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        SCHEDULES.keep(&tx, &schedule.id, owner)?;
        self.save_schedule(owner.scope(), schedule)?;
        tx.commit().map_err(sql)
    }

    /// Deletes the schedules that `filter`, a condition on `?1`, picks, and whose they are: both or none, because a
    /// schedule that stays without its person is everyone's.
    pub(super) fn delete_schedules(&self, filter: &str, value: &str) -> Result<()> {
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        if SCHEDULES.exists(&tx)? {
            let people =
                format!("delete from schedule_people where schedule_id in (select id from schedules where {filter})");
            tx.execute(&people, [value]).map_err(sql)?;
        }
        tx.execute(&format!("delete from schedules where {filter}"), [value])
            .map_err(sql)?;
        tx.commit().map_err(sql)
    }
}

#[cfg(test)]
#[path = "schedule_person_tests.rs"]
mod tests;
