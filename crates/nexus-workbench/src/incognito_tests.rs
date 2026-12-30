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

#[tokio::test]
async fn the_next_start_deletes_an_incognito_session_that_a_crash_left() {
    let bench = Bench::new();
    let (workbench, project) = bench.open();
    let id = incognito_session(&workbench, &project).await;
    let plain = workbench.create_thread(new_thread(&project)).await.expect("plain").id;
    // The process ends without deleting it.
    workbench.shutdown().await;
    drop(workbench);

    // A second process beside the owner deletes nothing: the owner may still run it.
    let beside = open(&bench.file(), &bench.host);
    assert!(beside.record(&id).is_ok());
    drop(beside);
    let store = crate::Store::open(&bench.file()).expect("store");
    let again = Workbench::new(store, bench.host.clone(), crate::Config::default()).expect("the next start");
    assert!(again.record(&id).is_err(), "the incognito session is gone");
    assert!(again.record(&plain).is_ok(), "a normal session stays");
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
async fn a_failed_start_leaves_no_mark() {
    let bench = Bench::new();
    let (workbench, _) = bench.open();
    let id = "t_never";
    let begun = Begun::new(&workbench, id).expect("marked");
    drop(begun);
    assert!(!is(id));
    assert!(workbench.store().incognito_sessions().expect("read").is_empty());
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
    super::launch("t_flags", SessionAgent::Claude, true, &mut launch).expect("Claude runs incognito");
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
    assert!(super::launch("t_own", SessionAgent::Opencode, true, &mut launch).is_err());
    forget("t_own");
}
