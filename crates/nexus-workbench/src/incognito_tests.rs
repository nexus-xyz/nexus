use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::event::{PermissionMode, Via};
use crate::plan_then_key::tests::{NoStarts, open};
use crate::{NewThread, Workbench};

/// What the person wrote: it must not stay in the store file.
const SECRET: &str = "incognito-secret-4c1f9e";

fn new_thread(project: &str) -> NewThread {
    NewThread {
        name: None,
        project_id: project.into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::Default,
        effort: None,
        via: Via::Subscription,
        provider: None,
        text: format!("{SECRET} hello"),
        images: vec![],
        worktree: None,
        parent: None,
        orchestration: false,
        fast: false,
    }
}

/// Starts an incognito session as `createSession` does: marked before it exists.
async fn incognito_session(workbench: &Workbench, project: &str) -> String {
    let request = uuid::Uuid::new_v4().to_string();
    let id = crate::creation_thread_id(&request).expect("id");
    let begun = Begun::new(workbench, &id).expect("marked");
    let made = workbench.create_thread_once(new_thread(project), &request).await;
    assert_eq!(made.expect("session").id, id);
    begun.keep();
    id
}

/// Whether the store's file or its write-ahead log hold `text` anywhere, deleted pages included.
fn on_disk(file: &Path, text: &str) -> bool {
    let wal = file.with_extension("sqlite3-wal");
    [file, wal.as_path()].iter().any(|path| {
        std::fs::read(path).is_ok_and(|bytes| bytes.windows(text.len()).any(|window| window == text.as_bytes()))
    })
}

struct Bench {
    folder: tempfile::TempDir,
    host: Arc<NoStarts>,
}

impl Bench {
    fn new() -> Bench {
        Bench {
            folder: tempfile::tempdir().expect("folder"),
            host: Arc::new(NoStarts::default()),
        }
    }

    fn file(&self) -> std::path::PathBuf {
        self.folder.path().join("workbench.sqlite3")
    }

    fn open(&self) -> (Workbench, String) {
        let workbench = open(&self.file(), &self.host);
        let project = workbench.add_project(self.folder.path()).expect("project");
        (workbench, project.id)
    }
}

#[tokio::test]
async fn an_incognito_session_gets_no_title_from_its_message_and_no_sync() {
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    let record = workbench.record(&id).expect("record");
    assert_eq!(record.summary.title, TITLE);
    assert!(!record.automatic_title, "no model names it");
    assert!(workbench.store().sync_target(&id).expect("read").is_none());
    assert_eq!(workbench.inherited_sync_identity(&record), None);
}

#[tokio::test]
async fn deleting_an_incognito_session_leaves_nothing_in_the_store_file() {
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    assert!(on_disk(&bench.file(), SECRET), "the message is logged while it is open");

    workbench.delete_thread(&id).await.expect("deleted");
    assert!(!on_disk(&bench.file(), SECRET));
    assert!(!is(&id));
    assert!(workbench.store().incognito_sessions().expect("read").is_empty());
    assert!(!scratch(&id).exists());
}

/// Everything the search index holds in its own tables, deleted text included: FTS5 does not zero it.
fn search_pages(file: &Path) -> (Vec<Vec<u8>>, i64) {
    let db = rusqlite::Connection::open(file).expect("open");
    let mut blocks = db
        .prepare("select block from events_fts_data order by id")
        .expect("data");
    let blocks = blocks
        .query_map([], |row| row.get(0))
        .expect("read")
        .collect::<rusqlite::Result<Vec<Vec<u8>>>>()
        .expect("blocks");
    let rows = db
        .query_row("select count(*) from events_fts_content", [], |row| row.get(0))
        .expect("content");
    (blocks, rows)
}

#[tokio::test]
async fn an_incognito_sessions_messages_never_reach_the_search_index() {
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let before = search_pages(&bench.file());
    let id = incognito_session(&workbench, &project).await;
    assert_eq!(
        search_pages(&bench.file()),
        before,
        "nothing is indexed while it is open"
    );

    workbench.delete_thread(&id).await.expect("deleted");
    assert_eq!(search_pages(&bench.file()), before);
    // A normal session's messages are indexed.
    workbench.create_thread(new_thread(&project)).await.expect("plain");
    assert_ne!(search_pages(&bench.file()), before);
}

/// Far less than the store's wait for a lock: a delete or a start that waited for the reader would take longer.
const AT_ONCE: std::time::Duration = std::time::Duration::from_secs(2);

/// Another app that reads the store, as an older app does while this one takes over.
fn reading(file: &Path) -> rusqlite::Connection {
    let reader = rusqlite::Connection::open(file).expect("reader");
    reader.execute_batch("begin").expect("begin");
    let _: i64 = reader
        .query_row("select count(*) from threads", [], |row| row.get(0))
        .expect("a read that holds the log");
    reader
}

#[tokio::test]
async fn a_reader_holding_the_log_delays_no_delete_or_start_and_a_later_start_empties_it() {
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    let reader = reading(&bench.file());

    let began = std::time::Instant::now();
    workbench.delete_thread(&id).await.expect("deleted");
    assert!(began.elapsed() < AT_ONCE, "the delete waited {:?}", began.elapsed());
    assert!(workbench.record(&id).is_err(), "its rows are gone");
    assert_eq!(
        workbench.store().incognito_sessions().expect("read"),
        std::slice::from_ref(&id)
    );
    assert!(on_disk(&bench.file(), SECRET), "the log still holds the message");
    workbench.shutdown().await;
    drop(workbench);

    // The engine starts while the reader still holds the log: it tries, and does not wait.
    let began = std::time::Instant::now();
    let store = crate::Store::open(&bench.file()).expect("store");
    let held = Workbench::new(store, bench.host.clone(), crate::Config::default()).expect("a start");
    assert!(began.elapsed() < AT_ONCE, "the start waited {:?}", began.elapsed());
    assert_eq!(
        held.store().incognito_sessions().expect("read"),
        std::slice::from_ref(&id)
    );
    held.shutdown().await;
    drop(held);

    reader.execute_batch("commit").expect("commit");
    drop(reader);
    let store = crate::Store::open(&bench.file()).expect("store");
    let again = Workbench::new(store, bench.host.clone(), crate::Config::default()).expect("the next start");
    assert!(again.store().incognito_sessions().expect("read").is_empty());
    assert!(!on_disk(&bench.file(), SECRET));
}

#[tokio::test]
async fn the_next_start_deletes_an_incognito_session_that_a_crash_left() {
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    let plain = workbench.create_thread(new_thread(&project)).await.expect("plain").id;
    let attachments = bench.folder.path().join("attachments");
    let attached = |id: &str| crate::attachments::session_dir(&attachments, id).expect("a folder");
    // An upload it took but no message sent yet waits beside the others.
    let staged = |id: &str| attachments.join(".uploads").join(format!("{id}.u1.done"));
    for id in [&id, &plain] {
        std::fs::create_dir_all(attached(id)).expect("folder");
        std::fs::write(attached(id).join("notes.txt"), SECRET).expect("an attached file");
        std::fs::create_dir_all(staged(id).parent().expect("uploads")).expect("uploads");
        std::fs::write(staged(id), SECRET).expect("a staged upload");
    }
    // The process ends without deleting it.
    workbench.shutdown().await;
    drop(workbench);

    // A second process beside the owner deletes nothing: the owner may still run it.
    let beside = open(&bench.file(), &bench.host);
    assert!(beside.record(&id).is_ok());
    drop(beside);
    let store = crate::Store::open(&bench.file()).expect("store");
    let config = crate::Config {
        attachments: Some(attachments.clone()),
        ..crate::Config::default()
    };
    let again = Workbench::new(store, bench.host.clone(), config).expect("the next start");
    assert!(again.record(&id).is_err(), "the incognito session is gone");
    assert!(!attached(&id).exists(), "its attached files too");
    assert!(!staged(&id).exists(), "and its staged upload");
    assert!(again.record(&plain).is_ok(), "a normal session stays");
    assert!(attached(&plain).exists() && staged(&plain).exists(), "with its files");
    assert!(again.store().incognito_sessions().expect("read").is_empty());
}

/// The files in `folder` and below that hold `text`.
fn holding(folder: &Path, text: &str) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).expect("a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(holding(&path, text));
        } else if on_disk(&path, text) {
            found.push(path);
        }
    }
    found
}

/// A move of an upload that fails halfway, as on Windows for a file that another process holds, leaves the upload where
/// it was sent: the cleanup deletes it there. The mark stays while a file of the session stays.
#[cfg(unix)]
#[tokio::test]
async fn an_upload_that_does_not_move_is_deleted_where_it_was_sent() {
    use base64::Engine;
    let name = "private-name-5be1.txt";
    for blocked in ["done", "about"] {
        let bench = Bench::new();
        let root = bench.folder.path().join("attachments");
        let store = crate::Store::open(&bench.file()).expect("store");
        let config = crate::Config {
            attachments: Some(root.clone()),
            ..crate::Config::default()
        };
        let workbench = Workbench::new(store, bench.host.clone(), config).expect("a start");
        let about = crate::attachments::About {
            name: name.into(),
            media_type: "text/plain".into(),
        };
        let data = base64::engine::general_purpose::STANDARD.encode(SECRET);
        crate::attachments::append(&root, crate::attachments::NO_SESSION, "u1", &data, true, &about).expect("sent");
        let id = format!("t_{blocked}");
        // A folder where the moved file would go: its move fails.
        let blocker = root.join(".uploads").join(format!("{id}.u1.{blocked}"));
        std::fs::create_dir_all(blocker.join("held")).expect("a blocker");

        let begun = Begun::new(&workbench, &id).expect("marked");
        assert!(take_upload(&workbench.store(), &root, &id, "u1").is_err(), "{blocked}");
        drop(begun);
        for private in [SECRET, name] {
            let left = holding(bench.folder.path(), private);
            assert_eq!(left, Vec::<std::path::PathBuf>::new(), "{blocked}: {private}");
        }
        assert_eq!(
            workbench.store().incognito_sessions().expect("read"),
            std::slice::from_ref(&id)
        );

        std::fs::remove_dir_all(&blocker).expect("unblocked");
        recover(&workbench.store(), Some(&root)).expect("the next start");
        assert!(workbench.store().incognito_sessions().expect("read").is_empty());
        assert!(workbench.store().incognito_uploads(&id).expect("read").is_empty());
    }
}

/// The copy that a layout step takes at the next start comes before that start deletes what a crash left.
#[tokio::test]
async fn a_copy_before_a_layout_step_keeps_no_incognito_session_that_a_crash_left() {
    use crate::store::layout::{STEPS, Step};
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    let plain = NewThread {
        text: "a normal session".into(),
        ..new_thread(&project)
    };
    let plain = workbench.create_thread(plain).await.expect("plain").id;
    workbench.shutdown().await;
    drop(workbench);

    let mut steps: Vec<Step> = STEPS
        .iter()
        .map(|step| Step {
            min_writer: step.min_writer,
            only_adds: step.only_adds,
            run: step.run,
        })
        .collect();
    steps.push(Step {
        min_writer: 1,
        only_adds: false,
        run: |db| db.execute_batch("create table later (n)"),
    });
    let stepped = crate::Store::open_to(&bench.file(), &steps).expect("the step");
    assert!(stepped.thread(&plain).expect("read").is_some());
    drop(stepped);
    let copies: Vec<_> = std::fs::read_dir(bench.folder.path())
        .expect("folder")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.to_string_lossy().contains(".before-layout-"))
        .collect();
    assert_eq!(copies.len(), 1, "the step took a copy");
    assert!(!on_disk(&copies[0], SECRET));
    let copied = rusqlite::Connection::open(&copies[0]).expect("the copy");
    let count = |sql: &str| copied.query_row(sql, [], |row| row.get::<_, i64>(0)).expect(sql);
    assert_eq!(
        count("select count(*) from threads"),
        1,
        "a normal session stays in the copy"
    );
    assert_eq!(count("select count(*) from incognito_sessions"), 0);
    drop(copied);

    let store = crate::Store::open(&bench.file()).expect("store");
    let again = Workbench::new(store, bench.host.clone(), crate::Config::default()).expect("the next start");
    assert!(again.record(&id).is_err(), "the next start deleted it from the file");
    drop(again);
    assert_eq!(holding(bench.folder.path(), SECRET), Vec::<std::path::PathBuf>::new());
}

/// A scratch folder that can't go keeps the session's mark, and the next start deletes it. A folder nobody may write
/// in stands for a file that Windows keeps open.
#[cfg(unix)]
#[tokio::test]
async fn a_scratch_folder_that_stays_keeps_the_mark_until_the_next_start() {
    use std::os::unix::fs::PermissionsExt;

    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    let locked = scratch(&id).join("opencode");
    std::fs::create_dir_all(&locked).expect("folder");
    std::fs::write(locked.join("opencode.db"), SECRET).expect("its database");
    let mode = |bits| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(bits)).expect("mode");
    mode(0o500);

    workbench.delete_thread(&id).await.expect("deleted");
    assert!(workbench.record(&id).is_err(), "the session is gone");
    assert!(!is(&id));
    assert_eq!(
        workbench.store().incognito_sessions().expect("read"),
        std::slice::from_ref(&id)
    );
    workbench.shutdown().await;
    drop(workbench);

    mode(0o700);
    let store = crate::Store::open(&bench.file()).expect("store");
    let again = Workbench::new(store, bench.host.clone(), crate::Config::default()).expect("the next start");
    assert!(!scratch(&id).exists());
    assert!(again.store().incognito_sessions().expect("read").is_empty());
}

#[tokio::test]
async fn an_incognito_session_is_not_copied() {
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    let fork = workbench.fork_thread(&id, None).await;
    assert_eq!(fork.err().as_deref(), Some(NO_COPY));
}

#[tokio::test]
async fn a_commands_answer_about_an_incognito_session_stays_in_memory_until_its_delete() {
    use crate::command_answers::Kept;
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    let title = "renamed-3e7a1b-incognito";
    let args = serde_json::json!({ "session": id, "title": title });
    let args = args.as_object().expect("arguments");
    let answer = serde_json::json!({ "row": { "id": id, "title": title } });
    let rename = || async { (answer.clone(), true) };

    let first = workbench
        .command_once("updateSession", args, "rename-1", rename())
        .await;
    assert_eq!(first.expect("answer"), Kept::Answer(answer.clone()));
    let again = async { panic!("a repeat does not run") };
    let repeat = workbench.command_once("updateSession", args, "rename-1", again).await;
    assert_eq!(repeat.expect("answer"), Kept::Answer(answer.clone()));
    assert!(!on_disk(&bench.file(), title));

    workbench.delete_thread(&id).await.expect("deleted");
    let gone = serde_json::json!({ "error": "no such session" });
    let after = workbench
        .command_once("updateSession", args, "rename-1", async { (gone.clone(), true) })
        .await;
    assert_eq!(
        after.expect("ran again"),
        Kept::Answer(gone),
        "the delete forgot the answer"
    );
    assert!(!on_disk(&bench.file(), title));
}

/// A rename frees the pages of the old title: they are zeroed then, as no later delete reaches a free page.
#[tokio::test]
async fn a_renamed_incognito_session_leaves_no_old_title_after_another_ones_delete() {
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    let earlier = incognito_session(&workbench, &project).await;
    workbench.delete_thread(&earlier).await.expect("deleted");
    let marker = "old-title-9d2f6c-incognito";
    let retitle = |title: String| {
        let patch = crate::ThreadPatch {
            title: Some(title),
            ..Default::default()
        };
        workbench.update(&id, patch).expect("renamed");
    };
    retitle(marker.repeat(27_000 / marker.len()));
    retitle("short".into());
    workbench.delete_thread(&id).await.expect("deleted");
    assert!(!on_disk(&bench.file(), marker));
}

#[tokio::test]
async fn a_failed_start_leaves_no_mark() {
    let bench = Bench::new();
    let (workbench, _) = bench.open();
    let id = "t_never";
    let begun = Begun::new(&workbench, id).expect("marked");
    drop(begun);
    assert!(!is(id));
    assert!(workbench.store().incognito_sessions().expect("read").is_empty());
}

/// Removes what a launch alone made for session `id`.
fn forget(id: &str) {
    sessions().remove(id);
    let _ = std::fs::remove_dir_all(scratch(id));
}

fn launch_of(args: &[&str]) -> Launch {
    Launch {
        attribution: None,
        spawn: crate::process::Spawn {
            program: "agent".into(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            env: HashMap::new(),
            cwd: "/r".into(),
        },
        nexus_session: None,
        subscription_usage: None,
        local_run: None,
        local_provider: None,
        model: None,
        session_mcp: crate::mcp_servers::SessionMcp::default(),
    }
}

#[test]
fn an_incognito_launch_shares_no_memory_and_takes_its_agents_flags() {
    let mut launch = launch_of(&["-p"]);
    agent_launch("t_flags", SessionAgent::Claude, true, &mut launch).expect("Claude runs incognito");
    let env = &launch.spawn.env;
    assert_eq!(
        env.get(nexus_agent_memory::tools::SHARING_ENV).map(String::as_str),
        Some(nexus_agent_memory::Sharing::Off.as_str())
    );
    assert!(launch.spawn.args.iter().any(|arg| arg == "--no-session-persistence"));
    assert_eq!(
        env.get("CLAUDE_CODE_SKIP_PROMPT_HISTORY").map(String::as_str),
        Some("1")
    );
    forget("t_flags");
}

#[test]
fn an_agent_that_keeps_its_own_history_is_refused() {
    assert!(admits(SessionAgent::Claude, true).is_ok());
    assert!(admits(SessionAgent::Codex, true).is_ok());
    assert!(admits(SessionAgent::Opencode, false).is_ok());
    assert!(admits(SessionAgent::Opencode, true).is_err());
    let mut launch = launch_of(&[]);
    assert!(agent_launch("t_own", SessionAgent::Opencode, true, &mut launch).is_err());
    forget("t_own");
}
