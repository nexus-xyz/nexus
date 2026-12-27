use rusqlite::params;
use serde_json::json;

use super::super::{Store, test_record};
use super::*;
use crate::session_owner::Maker;

/// Schedules of an earlier version: the id, the organization, and the sign-in that kept it. Ada signed in twice (`a1`,
/// `a2`), Bea once (`b1`). Gateway named nobody for `x1`.
const EARLIER: &[(&str, &str, Option<&str>)] = &[
    ("alone-1", "g|alone", Some("a1")),
    ("alone-2", "g|alone", Some("a2")),
    ("shared-1", "g|shared", Some("a1")),
    ("shared-2", "g|shared", Some("b1")),
    ("no-keeper", "g|no-keeper", None),
    ("not-named", "g|not-named", Some("x1")),
    ("with-session", "g|with-session", Some("a1")),
    ("beas-session", "g|beas-session", Some("a1")),
    ("new-session", "g|new-session", Some("a1")),
    ("no-account", "|", Some("a1")),
];
/// Sessions there: the organization, and the sign-in of the last run.
const SESSIONS: &[(&str, Option<&str>)] = &[
    ("g|with-session", Some("a2")),
    ("g|beas-session", Some("b1")),
    ("g|new-session", None),
];

fn schedule(id: &str, kept_by: Option<&str>) -> Schedule {
    serde_json::from_value(json!({
        "id": id, "projectId": "p", "title": id, "prompt": "Triage", "agent": "claude", "model": null,
        "permissionMode": "plan", "effort": null, "via": "nexus", "worktree": false,
        "when": {"kind": "manual"}, "enabled": true, "maxRunsPerDay": 3, "catchUp": false, "createdAt": 1,
        "createdBy": null, "anchor": 1, "nextRunAt": null, "day": 0, "runsOnDay": 0, "runs": [], "webhook": false,
        "keptBy": kept_by,
    }))
    .expect("a schedule")
}

fn maker(store: &Store, id: &str) -> Maker {
    let (owner, _) = store.listed_schedule(id).expect("reads").expect("a schedule");
    owner.maker().clone()
}

/// A wrong name would hide a schedule from its own person, so only the certain ones get one.
#[test]
fn only_certain_schedules_of_an_earlier_version_get_a_person() {
    let dir = tempfile::tempdir().expect("folder");
    let file = dir.path().join("workbench.sqlite3");
    let earlier = || Store::open_to(&file, &[person::STEP]).unwrap_or_else(|error| panic!("{error}"));
    let now = || Store::open(&file).unwrap_or_else(|error| panic!("{error}"));
    let bodies = |store: &Store| -> Vec<(String, String)> {
        let mut query = store
            .db
            .prepare("select id, body from schedules order by id")
            .expect("query");
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).expect("rows");
        rows.map(|row| row.expect("a row")).collect()
    };
    let before = {
        let store = earlier();
        for (identity, person) in [("a1", "Ada"), ("a2", "Ada"), ("b1", "Bea")] {
            store.set_sign_in_person(identity, Some(person)).expect("named");
        }
        for (id, scope, kept_by) in EARLIER {
            store.save_schedule(scope, &schedule(id, *kept_by)).expect("saved");
        }
        for (scope, ran) in SESSIONS {
            store.insert_thread(&test_record(scope, scope)).expect("a session");
            let ran_by = "update threads set owner_identity = ?2 where id = ?1";
            store.db.execute(ran_by, params![scope, ran]).expect("ran");
        }
        bodies(&store)
    };

    let store = now();
    assert_eq!(bodies(&store), before, "each row stays as it was");
    for (id, ..) in EARLIER {
        let expected = match *id {
            "alone-1" | "alone-2" | "with-session" => Maker::Person("Ada".into()),
            _ => Maker::Anyone,
        };
        assert_eq!(maker(&store, id), expected, "{id}");
    }
    drop(store);

    // The earlier version runs again: it saves one of Ada's, and makes one.
    let old = earlier();
    old.save_schedule("g|alone", &schedule("alone-1", Some("b1")))
        .expect("saved");
    old.save_schedule("g|alone", &schedule("later", Some("a1")))
        .expect("saved");
    drop(old);
    assert_eq!(maker(&now(), "alone-1"), Maker::Person("Ada".into()));
    assert_eq!(maker(&now(), "later"), Maker::Anyone);
}

/// A save, by whoever, leaves the person as it is. A delete forgets it.
#[test]
fn the_person_of_a_schedule_is_set_once() {
    let store = Store::in_memory().expect("store");
    let owner = SessionOwner::new("g|org", Maker::Person("Ada".into()));
    store.add_schedule(&owner, &schedule("s", Some("a1"))).expect("added");
    store.save_schedule("g|org", &schedule("s", Some("b1"))).expect("saved");
    assert_eq!(maker(&store, "s"), Maker::Person("Ada".into()));
    store.delete_schedule("s").expect("deleted");
    let left: i64 = store
        .db
        .query_row("select count(*) from schedule_people", [], |row| row.get(0))
        .expect("counts");
    assert_eq!(left, 0);
}

/// A delete that fails leaves the schedule with its person.
#[test]
fn a_delete_that_fails_keeps_the_person() {
    let store = Store::in_memory().expect("store");
    let owner = SessionOwner::new("g|org", Maker::Person("Ada".into()));
    store.add_schedule(&owner, &schedule("s", Some("a1"))).expect("added");
    let fails = "create temp trigger stays before delete on schedules begin select raise(abort, 'stays'); end";
    store.db.execute_batch(fails).expect("a trigger");
    store.delete_schedule("s").expect_err("the schedule stays");
    assert_eq!(maker(&store, "s"), Maker::Person("Ada".into()));
    store.remove_project("p").expect_err("the schedule stays");
    assert_eq!(maker(&store, "s"), Maker::Person("Ada".into()));
}
