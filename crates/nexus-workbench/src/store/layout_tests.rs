//! The store file's layout across versions: files of earlier releases, a step and its copy, a step that fails, a file
//! from a newer app, and several apps at once.

use super::*;
use crate::event::WbEvent;
use crate::store::{Store, test_record};

/// Every layout that a release made, as `sqlite_master` had it after that release's own `Store::open`. A statement
/// comes after the releases that have it.
const RELEASED: &str = include_str!("fixtures/released_layouts.sql");

const ADDS: Step = Step {
    min_writer: 1,
    only_adds: false,
    run: |db| db.execute_batch("create table marks (n); insert into marks values (1)"),
};
const ADDS_MORE: Step = Step {
    min_writer: 1,
    only_adds: false,
    run: |db| db.execute_batch("insert into marks values (2)"),
};
const BREAKS: Step = Step {
    min_writer: 2,
    only_adds: false,
    run: |db| db.execute_batch("alter table projects rename column name to title"),
};
const FAILS_HALFWAY: Step = Step {
    min_writer: 2,
    only_adds: false,
    run: |db| db.execute_batch("delete from events; alter table threads drop column title; select * from nowhere"),
};

fn open(file: &Path, steps: &[Step]) -> Store {
    Store::open_to(file, steps).unwrap_or_else(|error| panic!("{error}"))
}

fn refusal(file: &Path, steps: &[Step]) -> String {
    match Store::open_to(file, steps) {
        Err(OpenError::Refused(error)) => error,
        Err(OpenError::Failed(error)) => panic!("failed, not refused: {error}"),
        Ok(_) => panic!("opened"),
    }
}

fn say(store: &Store, thread: &str, text: &str) {
    let event: WbEvent = serde_json::from_value(serde_json::json!({ "kind": "user", "text": text })).expect("event");
    store.append(thread, 1, &event).expect("append");
}

fn raw(file: &Path) -> Connection {
    Connection::open(file).expect("raw")
}

fn number(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).expect(sql)
}

/// Every row of every table, by its columns now. The search index's own tables follow from it.
fn contents(db: &Connection) -> Vec<(String, String, Vec<String>)> {
    let texts = |sql: &str| -> Vec<String> {
        let mut query = db.prepare(sql).expect(sql);
        let rows = query.query_map([], |row| row.get(0)).expect(sql);
        rows.collect::<rusqlite::Result<_>>().expect(sql)
    };
    let tables = texts(
        "select name from sqlite_master where type = 'table' and name not like 'sqlite_%' and name not like 'events_fts_%'",
    );
    let read = |table: String| {
        let columns = texts(&format!(
            "select 'quote(' || name || ')' from pragma_table_info('{table}')
             where '{table}.' || name not in ('threads.idle_reaped', 'schedules.token')"
        ));
        let row = columns.join(" || ',' || ");
        let rows = texts(&format!("select {row} from {table} order by 1"));
        (table, row, rows)
    };
    tables.into_iter().map(read).collect()
}

fn assert_kept(db: &Connection, before: &[(String, String, Vec<String>)], of: &str) {
    for (table, row, rows) in before {
        let mut query = db
            .prepare(&format!("select {row} from {table}"))
            .unwrap_or_else(|error| panic!("{of}, {table}: {error}"));
        let now: Vec<String> = query
            .query_map([], |row| row.get(0))
            .and_then(Iterator::collect)
            .expect("rows");
        for row in rows {
            assert!(now.contains(row), "{of}: {table} lost or changed {row}; it has {now:?}");
        }
    }
}

/// The releases with a layout of their own, and the statements of each.
fn released() -> Vec<(&'static str, Vec<&'static str>)> {
    let mut releases: Vec<(&str, Vec<&str>)> = Vec::new();
    for block in RELEASED.split("\n-- in ").skip(1) {
        let (names, sql) = block.split_once('\n').expect("a statement");
        for name in names.split(' ') {
            match releases.iter_mut().find(|(release, _)| *release == name) {
                Some((_, statements)) => statements.push(sql),
                None => releases.push((name, vec![sql])),
            }
        }
    }
    releases
}

/// Makes `file` as a release left it, with a session, its log, and a row in every other table.
fn make(file: &Path, statements: &[&str]) {
    let db = raw(file);
    db.pragma_update(None, "journal_mode", "wal").expect("wal");
    db.execute_batch("begin").expect("begin");
    for sql in statements {
        db.execute_batch(sql).unwrap_or_else(|error| panic!("{sql}: {error}"));
    }
    db.execute_batch(
        r#"insert into projects (id, name, path, added_at) values ('p', 'Project', '/tmp/p', 1);
           insert into threads (id, project_id, scope, title, agent, permission_mode, via, status, native_id,
                                created_at, updated_at, listed_at, acted_at)
             values ('a', 'p', 'org', 'Fix the build', 'claude', 'default', 'nexus', 'idle', 'n', 1, 2, 3, 4);
           insert into events values ('a', 1, 5, '{"kind":"user","text":"rotate the signing key"}');"#,
    )
    .expect("a session");
    for (table, _, rows) in contents(&db) {
        if !rows.is_empty() {
            continue;
        }
        let mut query = db
            .prepare("select name, lower(type) from pragma_table_info(?1)")
            .expect("columns");
        let (names, values): (Vec<String>, Vec<String>) = query
            .query_map([&table], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .expect("columns")
            .map(|column| {
                let (name, kind) = column.expect("column");
                let value = match kind.as_str() {
                    "integer" => "1".into(),
                    "blob" => "x'07070707070707070707070707070707'".into(),
                    _ => format!("'{table} {name}'"),
                };
                (name, value)
            })
            .unzip();
        let sql = format!(
            "insert into {table} ({}) values ({})",
            names.join(","),
            values.join(",")
        );
        db.execute_batch(&sql).unwrap_or_else(|error| panic!("{sql}: {error}"));
    }
    db.execute_batch("commit").expect("commit");
}

/// A file as the oldest release left it.
fn oldest(folder: &Path) -> PathBuf {
    let file = folder.join("workbench.sqlite3");
    make(&file, &released()[0].1);
    file
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("folder")
        .map(|entry| entry.expect("entry").file_name().into_string().expect("name"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_file_of_every_release_opens_with_all_its_rows() {
    for (release, statements) in released() {
        let dir = tempfile::tempdir().expect("folder");
        let file = dir.path().join("workbench.sqlite3");
        make(&file, &statements);
        let mut before = contents(&raw(&file));
        // The set-up drops this one on purpose: marks of what the session server had, and no sessions.
        before.retain(|(table, ..)| table != "session_server_confirmed");
        let store = Store::open(&file).unwrap_or_else(|error| panic!("{release}: {error}"));
        assert_kept(&store.db, &before, release);
        let sessions = store.threads("org").expect("sessions");
        assert_eq!(sessions[0].summary.title, "Fix the build", "{release}");
        assert_eq!(store.events_after("a", 0).expect("log").len(), 1, "{release}");
        assert_eq!(number(&store.db, "pragma user_version"), newest(STEPS), "{release}");
    }
}

#[test]
fn a_step_runs_once_after_a_whole_copy_while_an_older_app_works_on() {
    let dir = tempfile::tempdir().expect("folder");
    let file = dir.path().join("workbench.sqlite3");
    // The older app is open, and what it wrote last is only in the write-ahead log.
    let older = open(&file, &[]);
    older.insert_thread(&test_record("a", "org")).expect("session");
    say(&older, "a", "before");
    let mine = dir.path().join("workbench.sqlite3.before-layout-mine");
    std::fs::write(&mine, "the person's own").expect("own file");
    let before = contents(&raw(&file));

    let newer = open(&file, &[ADDS]);
    let copy = copies(&file).expect("copies").remove(0);
    let copied = raw(&copy);
    assert_kept(&copied, &before, "the copy");
    assert_eq!(number(&copied, "pragma user_version"), 1, "copied before the step");
    assert_eq!(
        number(&copied, "select count(*) from sqlite_master where name = 'marks'"),
        0
    );
    drop(copied);

    // Both go on with the same file, and the older app neither lowers the number nor runs anything again.
    say(&older, "a", "during");
    drop(older);
    say(&open(&file, &[]), "a", "after");
    assert_eq!(newer.events_after("a", 0).expect("log").len(), 3);
    drop(newer);
    let again = open(&file, &[ADDS]);
    assert_eq!(number(&again.db, "pragma user_version"), 2);
    assert_eq!(number(&again.db, "select count(*) from marks"), 1);
    assert_eq!(
        copies(&file).expect("copies"),
        std::slice::from_ref(&copy),
        "no step, no copy"
    );
    drop(again);

    // Each later update leaves one more, and only the last two stay.
    drop(open(&file, &[ADDS, ADDS_MORE]));
    let last = open(&file, &[ADDS, ADDS_MORE, ADDS_MORE]);
    assert_eq!(number(&last.db, "select count(*) from marks"), 3);
    drop(last);
    let kept = copies(&file).expect("copies");
    assert_eq!(kept.len(), 2);
    assert!(!kept.contains(&copy), "the oldest went");
    assert_eq!(
        number(&raw(&kept[1]), "select count(*) from marks"),
        2,
        "the newest is of the last update"
    );
    assert!(mine.exists(), "a file that is not one of our copies stays");
    let partial = |name: &String| name.contains("partial");
    assert!(!names(dir.path()).iter().any(partial), "no half copy is left");
}

#[test]
fn a_step_that_fails_halfway_leaves_the_sessions_as_they_were() {
    let dir = tempfile::tempdir().expect("folder");
    let file = oldest(dir.path());
    let before = contents(&raw(&file));
    let said = refusal(&file, &[ADDS, FAILS_HALFWAY]);
    assert!(said.contains("nowhere") && said.contains("left it as it was"), "{said}");
    let db = raw(&file);
    assert_kept(&db, &before, "after the failure");
    assert_eq!(number(&db, "pragma user_version"), 2, "the step before it stays done");
    drop(db);
    // An app with the step repaired goes on from there.
    let store = open(&file, &[ADDS, ADDS_MORE]);
    assert_eq!(number(&store.db, "select count(*) from marks"), 2);
}

#[test]
fn an_app_too_old_for_the_file_changes_nothing_and_says_so() {
    let dir = tempfile::tempdir().expect("folder");
    const NEXT: Step = Step {
        min_writer: newest(STEPS) + 1,
        ..BREAKS
    };
    const NEWER: &[Step] = &[
        crate::store::person::STEP,
        crate::store::schedule_person::STEP,
        crate::store::plan_back::STEP,
        crate::store::browser_sites::STEP,
        crate::store::incognito::STEP,
        NEXT,
    ];
    let newer = open(&dir.path().join("first.sqlite3"), NEWER);
    newer.insert_thread(&test_record("a", "org")).expect("session");
    // As a stopped newer app leaves it: its last writes only in the write-ahead log, and nobody has it open.
    let file = dir.path().join("workbench.sqlite3");
    let wal = beside(&file, "-wal");
    std::fs::copy(dir.path().join("first.sqlite3"), &file).expect("file");
    std::fs::copy(dir.path().join("first.sqlite3-wal"), &wal).expect("log");
    let bytes = || (std::fs::read(&file).expect("file"), std::fs::read(&wal).expect("log"));
    let before = bytes();

    let said = refusal(&file, &[]);
    assert!(said.contains("Update Nexus"), "{said}");
    assert!(
        Store::open_reading(&file).is_err_and(|error| error == said),
        "a reader says the same"
    );
    let started = crate::app_store::open(dir.path(), true);
    assert!(
        started.is_err_and(|error| error == said),
        "Desktop puts no empty store in its place"
    );
    let renamed = crate::scope_rename::rename(&file, "org", "other");
    assert!(renamed.is_err_and(|error| error.to_string() == said));
    assert!(before == bytes(), "the file or its log changed");
    drop(open(&file, NEWER));
}

#[test]
fn without_room_for_the_copy_nothing_changes() {
    let dir = tempfile::tempdir().expect("folder");
    let file = oldest(dir.path());
    let before = names(dir.path());
    let db = raw(&file);
    let size = std::fs::metadata(&file).expect("file").len();
    let Err(OpenError::Refused(said)) = copy(&db, &file, 2, |_| Some(size + SPARE - 1)) else {
        panic!("copied onto a full disk");
    };
    assert!(said.contains("Free up space"), "{said}");
    drop(db);
    assert_eq!(names(dir.path()), before);
    copy(&raw(&file), &file, 2, |_| Some(size + SPARE)).expect("just enough room");
    assert_eq!(copies(&file).expect("copies").len(), 1);
}

/// A step that only adds may not cost a person their sessions: not for the room of a copy, and not when it fails.
#[test]
fn a_step_that_only_adds_takes_no_copy_and_can_wait() {
    const LIGHT: Step = Step {
        only_adds: true,
        ..ADDS
    };
    const FAILS: Step = Step {
        only_adds: true,
        ..FAILS_HALFWAY
    };
    let dir = tempfile::tempdir().expect("folder");
    let file = oldest(dir.path());
    drop(open(&file, &[]));
    let before = contents(&raw(&file));

    say(&open(&file, &[FAILS, LIGHT]), "a", "Go on");
    assert_kept(&raw(&file), &before, "a step that failed");
    assert_eq!(
        number(&raw(&file), "pragma user_version"),
        1,
        "no later step runs either"
    );

    drop(open(&file, &[LIGHT]));
    assert_eq!(number(&raw(&file), "pragma user_version"), 2);
    assert_eq!(number(&raw(&file), "select count(*) from marks"), 1);
    let copies = |name: &String| name.contains("before-layout") || name.contains("copy-partial");
    assert!(!names(dir.path()).iter().any(copies), "{:?}", names(dir.path()));
    // An app from before the step.
    say(&open(&file, &[]), "a", "And on");
}

/// Real processes, started together on a file of the oldest release: each opens it, one of them updates it.
#[test]
fn several_apps_that_start_at_once_update_the_file_once() {
    const FILE: &str = "NEXUS_LAYOUT_TEST_FILE";
    const SLOW: Step = Step {
        min_writer: 1,
        only_adds: false,
        run: |db| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            (ADDS.run)(db)
        },
    };
    if let Some(file) = std::env::var_os(FILE).map(PathBuf::from) {
        while !beside(&file, ".go").exists() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        return say(&open(&file, &[SLOW]), "a", "hello");
    }
    let dir = tempfile::tempdir().expect("folder");
    let file = oldest(dir.path());
    let before = contents(&raw(&file));
    let apps: Vec<_> = (0..4)
        .map(|_| {
            crate::process::command(std::env::current_exe().expect("this test"))
                .args(["--exact", "--nocapture"])
                .arg("store::layout::tests::several_apps_that_start_at_once_update_the_file_once")
                .env(FILE, &file)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .expect("an app")
        })
        .collect();
    std::fs::write(beside(&file, ".go"), "").expect("go");
    for app in apps {
        let done = app.wait_with_output().expect("an app");
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }
    let db = raw(&file);
    assert_kept(&db, &before, "after four starts");
    assert_eq!(number(&db, "select count(*) from marks"), 1);
    assert_eq!(number(&db, "select count(*) from events"), 5);
    assert_eq!(copies(&file).expect("copies").len(), 1);
}

/// The Electron app brings the sessions of an installed Nexus app into its own store. It leaves a file alone when it does
/// not know its layout, and the person's sessions are then missing there.
#[test]
fn the_electron_app_knows_the_newest_layout() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop-next/src/host/carry/copy.ts");
    let copy = std::fs::read_to_string(&path).expect("the file that brings the sessions over");
    let known = copy
        .lines()
        .find_map(|line| line.strip_prefix("const LAYOUT = "))
        .and_then(|number| number.trim().parse::<i64>().ok());
    assert_eq!(
        known,
        Some(newest(crate::store::layout::STEPS)),
        "decide what the new layout means for {}, then change LAYOUT there",
        path.display()
    );
}
