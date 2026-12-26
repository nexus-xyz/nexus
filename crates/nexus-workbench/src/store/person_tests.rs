use rusqlite::params;

use super::super::{Store, test_record};
use super::*;

/// Sessions of an earlier version: the id, the organization, the sign-in of the last run, and whom it was stored in
/// Gateway for. Ada signed in twice (`a1`, `a2`), Bea once (`b1`). Gateway named nobody for `x1`.
const EARLIER: &[(&str, &str, Option<&str>, Option<&str>)] = &[
    ("alone-1", "g|alone", Some("a1"), None),
    ("alone-2", "g|alone", Some("a2"), None),
    ("shared-1", "g|shared", Some("a1"), None),
    ("shared-2", "g|shared", Some("b1"), None),
    ("shared-3", "g|shared", Some("a1"), Some("Bea")),
    ("never-ran-1", "g|never-ran", Some("a1"), None),
    ("never-ran-2", "g|never-ran", None, None),
    ("not-named-1", "g|not-named", Some("a1"), None),
    ("not-named-2", "g|not-named", Some("x1"), None),
    ("ran-hers-1", "g|ran-hers", Some("a1"), None),
    ("ran-hers-2", "g|ran-hers", Some("a1"), Some("Bea")),
    ("no-account", "|", Some("a1"), None),
];

fn add(store: &Store, id: &str, scope: &str) {
    store.insert_thread(&test_record(id, scope)).expect("a session");
}

fn makers(store: &Store) -> Vec<(String, Maker)> {
    let mut query = store
        .db
        .prepare("select id from threads order by rowid")
        .expect("query");
    let ids = query.query_map([], |row| row.get(0)).expect("ids");
    ids.map(|id| {
        let id: String = id.expect("an id");
        let maker = owner_of(&store.db, &id)
            .expect("reads")
            .expect("a session")
            .maker()
            .clone();
        (id, maker)
    })
    .collect()
}

/// A wrong name would hide a session from its own person, so only the certain ones get one.
#[test]
fn only_certain_sessions_of_an_earlier_version_get_a_person() {
    let dir = tempfile::tempdir().expect("folder");
    let file = dir.path().join("workbench.sqlite3");
    let earlier = || Store::open_to(&file, &[]).unwrap_or_else(|error| panic!("{error}"));
    let now = || Store::open(&file).unwrap_or_else(|error| panic!("{error}"));
    {
        let store = earlier();
        for (identity, person) in [("a1", "Ada"), ("a2", "Ada"), ("b1", "Bea")] {
            store.set_sign_in_person(identity, Some(person)).expect("named");
        }
        for (id, scope, ran, stored_for) in EARLIER {
            add(&store, id, scope);
            let ran_by = "update threads set owner_identity = ?2 where id = ?1";
            store.db.execute(ran_by, params![id, ran]).expect("ran");
            if let Some(owner) = stored_for {
                let stored =
                    "insert into session_sync_threads (thread_id, scope, owner, sync_id) values (?1, ?2, ?3, ?1)";
                store.db.execute(stored, params![id, scope, owner]).expect("stored");
            }
        }
    }

    let person = |id: &str| match id {
        "alone-1" | "alone-2" => Maker::Person("Ada".into()),
        "shared-3" | "ran-hers-2" => Maker::Person("Bea".into()),
        _ => Maker::Anyone,
    };
    let mut expected: Vec<_> = EARLIER.iter().map(|(id, ..)| ((*id).to_owned(), person(id))).collect();
    assert_eq!(makers(&now()), expected);

    // The earlier version runs again, and makes a session where Ada was alone.
    add(&earlier(), "later", "g|alone");
    expected.push(("later".into(), Maker::Anyone));
    assert_eq!(makers(&now()), expected);
}

/// A running session keeps the owner that it started with, also when Gateway says later whose that sign-in is.
#[test]
fn a_session_of_a_sign_in_follows_what_gateway_says_of_it() {
    let store = Store::in_memory().expect("store");
    let made_by = |sign_in: &str| SessionOwner::new("g|org", Maker::SignIn(sign_in.into()));
    let sees = |viewer: &str, sign_in: &str| {
        let reader = store.reader();
        reader.sees(&reader.viewer(Some(viewer)), &made_by(sign_in))
    };
    assert!(sees("machine", "machine") && !sees("machine", "a1"));
    // The credential is no person's, so the session names nobody.
    store.set_sign_in_person("machine", None).expect("said");
    store.set_sign_in_person("a1", Some("Ada")).expect("named");
    store.set_sign_in_person("a2", Some("Ada")).expect("named");
    assert!(sees("machine", "machine") && sees("a1", "machine"));
    assert!(sees("a2", "a1") && !sees("machine", "a1") && !sees("b1", "a1"));
}
