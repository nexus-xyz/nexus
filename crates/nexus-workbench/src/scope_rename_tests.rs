use super::*;
use crate::store::Store;

const OLD: &str = "https://gw.test|acme-old";
const NEW: &str = "https://gw.test|acme";
const OTHER: &str = "https://gw.test|globex";

fn store() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("test setup");
    let path = dir.path().join("workbench.sqlite3");
    drop(Store::open(&path).expect("test setup"));
    (dir, path)
}

fn thread(db: &Connection, id: &str, scope: &str) {
    db.execute(
        "insert into threads (id, project_id, scope, title, agent, permission_mode, via, status, native_id, created_at,
         updated_at) values (?1, 'p1', ?2, ?1, 'claude', 'default', 'subscription', 'idle', '', 1, 1)",
        [id, scope],
    )
    .expect("test setup");
}

fn preference(db: &Connection, scope: &str, value: &str) {
    db.execute(
        "insert into session_start_preferences values (?1, 'me', 'p1', ?2)",
        [scope, value],
    )
    .expect("test setup");
}

fn scope_of(db: &Connection, table: &str, key: &str, value: &str) -> Vec<String> {
    let mut statement = db
        .prepare(&format!("select scope from {table} where {key} = ?1 order by scope"))
        .expect("test setup");
    statement
        .query_map([value], |row| row.get(0))
        .expect("test setup")
        .collect::<Result<_, _>>()
        .expect("test setup")
}

#[test]
fn a_rename_moves_every_session_and_scoped_row_and_leaves_other_orgs_alone() {
    let (_dir, path) = store();
    let db = Connection::open(&path).expect("test setup");
    thread(&db, "t1", OLD);
    thread(&db, "t2", OLD);
    thread(&db, "t3", OTHER);
    preference(&db, OLD, "worktree");
    preference(&db, OTHER, "here");
    db.execute(
        "insert into schedules (id, scope, project_id, body) values ('s1', ?1, 'p1', '{}')",
        [OLD],
    )
    .expect("test setup");

    let moved = rename(&path, OLD, NEW).expect("test setup");

    assert_eq!(
        moved,
        Moved {
            rows: 4,
            kept: 0,
            links: 0
        }
    );
    assert_eq!(scope_of(&db, "threads", "id", "t1"), [NEW]);
    assert_eq!(scope_of(&db, "threads", "id", "t2"), [NEW]);
    assert_eq!(scope_of(&db, "threads", "id", "t3"), [OTHER]);
    assert_eq!(scope_of(&db, "schedules", "id", "s1"), [NEW]);
    assert_eq!(
        scope_of(&db, "session_start_preferences", "identity", "me"),
        [NEW, OTHER]
    );
    let store = Store::open(&path).expect("test setup");
    assert_eq!(store.threads(NEW).expect("test setup").len(), 2);
    assert!(store.threads(OLD).expect("test setup").is_empty());
    assert_eq!(store.threads(OTHER).expect("test setup").len(), 1);
}

#[test]
fn a_second_run_moves_nothing_and_the_new_keys_rows_win_a_clash() {
    let (_dir, path) = store();
    let db = Connection::open(&path).expect("test setup");
    thread(&db, "t1", OLD);
    thread(&db, "t2", NEW);
    preference(&db, OLD, "worktree");
    preference(&db, NEW, "here");

    assert_eq!(
        rename(&path, OLD, NEW).expect("test setup"),
        Moved {
            rows: 1,
            kept: 1,
            links: 0
        }
    );
    assert_eq!(
        rename(&path, OLD, NEW).expect("test setup"),
        Moved {
            rows: 0,
            kept: 1,
            links: 0
        }
    );

    assert_eq!(scope_of(&db, "threads", "id", "t1"), [NEW]);
    assert_eq!(scope_of(&db, "threads", "id", "t2"), [NEW]);
    let kept: String = db
        .query_row(
            "select preference from session_start_preferences where scope = ?1",
            [NEW],
            |row| row.get(0),
        )
        .expect("test setup");
    assert_eq!(kept, "here");
}

fn pick(local: &str, project: &str, rev: i64) -> crate::project_links::ProjectLink {
    crate::project_links::ProjectLink {
        gateway_project_id: project.to_string(),
        repo_key: "github.com/acme/web".to_string(),
        local_project_id: local.to_string(),
        manual: true,
        linked_at: 10,
        rev,
    }
}

/// The Projects mode's key, as the window sends its links under it (`projects_mode::scope` in nexus-desktop-models):
/// the gateway without a trailing `/`, the person and the handle.
fn link_key(gateway: &str, person: &str, handle: &str) -> String {
    format!("{}|{person}|{handle}", gateway.trim_end_matches('/'))
}

/// #2381: the old handle's link rows and drops go, for every person, so a folder the new handle dropped is no copy.
#[test]
fn an_org_rename_deletes_the_old_handles_link_rows_so_a_folder_the_new_handle_dropped_is_no_copy() {
    use crate::project_links::{drop_manual, own_copy, put_manual, read};
    let gateway = "https://gw.test/";
    let ann_old = link_key(gateway, "ann", "acme-old");
    let bob_old = link_key(gateway, "bob", "acme-old");
    let ann_new = link_key(gateway, "ann", "acme");
    let look_alike = link_key(gateway, "ann", "acme-old-2");
    let other_gateway = link_key("https://other.test", "ann", "acme-old");
    let (_dir, path) = store();
    let db = Connection::open(&path).expect("test setup");
    // Under the old handle, Ann put l1 in a project and dropped l2, and Bob put l5 in one. Under the new handle, Ann
    // dropped l1 and put l3 in a project.
    assert!(put_manual(&db, &ann_old, &pick("l1", "web", 1)).expect("test setup"));
    assert!(drop_manual(&db, &ann_old, "l2", 2, 20).expect("test setup"));
    assert!(put_manual(&db, &bob_old, &pick("l5", "web", 1)).expect("test setup"));
    assert!(drop_manual(&db, &ann_new, "l1", 3, 30).expect("test setup"));
    assert!(put_manual(&db, &ann_new, &pick("l3", "web", 4)).expect("test setup"));
    // Rows that stay: another organization whose handle starts the same, and the same handle on another gateway.
    assert!(put_manual(&db, &look_alike, &pick("l4", "api", 1)).expect("test setup"));
    assert!(put_manual(&db, &other_gateway, &pick("l6", "api", 1)).expect("test setup"));
    assert!(
        own_copy(&db, "l1").expect("test setup"),
        "the old handle's row counts before the rename"
    );

    let moved = rename_org(&path, gateway, "acme-old", "acme").expect("test setup");

    assert_eq!(moved.links, 3, "Ann's pick and drop, and Bob's pick");
    assert!(!own_copy(&db, "l1").expect("test setup"), "the new handle dropped l1");
    assert!(!own_copy(&db, "l5").expect("test setup"), "Bob's old row is gone too");
    assert!(own_copy(&db, "l3").expect("test setup"));
    assert!(
        own_copy(&db, "l4").expect("test setup"),
        "a look-alike handle keeps its links"
    );
    assert!(
        own_copy(&db, "l6").expect("test setup"),
        "another gateway keeps its links"
    );
    assert!(read(&db, &ann_old).expect("test setup").is_empty());
    assert!(read(&db, &bob_old).expect("test setup").is_empty());
    let old_drops: i64 = db
        .query_row(
            "select count(*) from project_link_drops where gateway = ?1",
            [&ann_old],
            |row| row.get(0),
        )
        .expect("test setup");
    assert_eq!(old_drops, 0);
    let new_drop: i64 = db
        .query_row(
            "select rev from project_link_drops where gateway = ?1 and local_project_id = 'l1'",
            [&ann_new],
            |row| row.get(0),
        )
        .expect("the new handle keeps its drop");
    assert_eq!(new_drop, 3);
    assert_eq!(read(&db, &ann_new).expect("test setup"), [pick("l3", "web", 4)]);
    assert_eq!(
        rename_org(&path, gateway, "acme-old", "acme").expect("test setup"),
        Moved::default()
    );
}

/// A rename of a session key alone deletes no link rows.
#[test]
fn a_session_key_rename_leaves_the_link_rows() {
    let (_dir, path) = store();
    let db = Connection::open(&path).expect("test setup");
    let ann_old = link_key("https://gw.test", "ann", "acme-old");
    assert!(crate::project_links::put_manual(&db, &ann_old, &pick("l1", "web", 1)).expect("test setup"));
    assert_eq!(rename(&path, OLD, NEW).expect("test setup"), Moved::default());
    assert!(crate::project_links::own_copy(&db, "l1").expect("test setup"));
}

#[test]
fn no_store_and_the_same_name_move_nothing() {
    let dir = tempfile::tempdir().expect("test setup");
    let missing = dir.path().join("workbench.sqlite3");
    assert_eq!(rename(&missing, OLD, NEW).expect("test setup"), Moved::default());
    assert!(!missing.exists());
    assert!(
        scopes_with_prefix(&missing, "https://gw.test|")
            .expect("test setup")
            .is_empty()
    );
    let (_dir, path) = store();
    assert_eq!(rename(&path, NEW, NEW).expect("test setup"), Moved::default());
}

#[test]
fn the_scopes_of_one_gateway_are_listed_once_each() {
    let (_dir, path) = store();
    let db = Connection::open(&path).expect("test setup");
    thread(&db, "t1", OLD);
    thread(&db, "t2", OLD);
    thread(&db, "t3", OTHER);
    thread(&db, "t4", "https://other.test|acme-old");
    thread(&db, "t5", "|");
    let scopes = scopes_with_prefix(&path, "https://gw.test|").expect("test setup");
    assert_eq!(scopes.into_iter().collect::<Vec<_>>(), [OLD, OTHER]);
}
