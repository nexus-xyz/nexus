//! A project's setup script (`nexus_workbench::setup`): it runs in a new session's worktree before the agent's first
//! turn, its output lands in the session's log, and a failure is shown there without keeping the agent from starting.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_protocol::args::GetTurnArgs;
use nexus_protocol::start::CreateSessionArgs;
use nexus_protocol::turns::TurnState;
use nexus_workbench::event::{PermissionMode, SessionAgent, SetupStatus, StoredEvent, TurnStatus, Usage, Via, WbEvent};
use nexus_workbench::process::{self, Spawn};
use nexus_workbench::store::Store;
use nexus_workbench::{
    Config, Emit, Host, Launch, LaunchRequest, NewThread, NewWorktree, ProcessEnd, ThreadPatch, Workbench,
};

use crate::support::script;

#[derive(Default)]
struct TestHost {
    memory: PathBuf,
    launches: Mutex<Vec<LaunchRequest>>,
}

impl Host for TestHost {
    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch, String>> {
        self.launches
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(request.clone());
        let env: HashMap<String, String> = [
            (
                "ANTHROPIC_BASE_URL".to_string(),
                "https://gateway.test/v1/anthropic".to_string(),
            ),
            ("FAKE_CLAUDE_DIR".to_string(), self.memory.to_string_lossy().to_string()),
        ]
        .into_iter()
        .collect();
        Box::pin(async move {
            Ok(Launch {
                session_mcp: Default::default(),
                attribution: None,
                spawn: Spawn {
                    program: PathBuf::from(env!("CARGO_BIN_EXE_fake-claude")),
                    args: request.args,
                    env,
                    cwd: request.cwd,
                },
                nexus_session: None,
                subscription_usage: None,
                local_run: None,
                local_provider: None,
                model: None,
            })
        })
    }

    fn ended(&self, _nexus_session: String, _end: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _model: &str, _usage: &Usage) -> Option<f64> {
        None
    }

    fn emit(&self, _emit: Emit) {}
}

fn git(dir: &Path, args: &[&str]) {
    let ok = process::command("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .current_dir(dir)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "git {args:?} failed in {}", dir.display());
}

struct Bench {
    workbench: Workbench,
    host: Arc<TestHost>,
    project: String,
    root: PathBuf,
}

/// The workbench of the store in `root`, as each start of the engine opens it.
fn open(root: &Path, host: Arc<TestHost>) -> Workbench {
    let store = Store::open(&root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let config = Config {
        scope: "gw|org".into(),
        worktrees: Some(root.join("worktrees")),
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    Workbench::new(store, host, config).unwrap_or_else(|e| panic!("{e}"))
}

/// A workbench with one git project and a worktrees folder.
fn bench(name: &str) -> Bench {
    let root = std::env::temp_dir().join(format!("nexus-workbench-setup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let repo = root.join("repo");
    let memory = root.join("memory");
    let _ = std::fs::create_dir_all(&repo);
    let _ = std::fs::create_dir_all(&memory);
    git(&repo, &["init", "--quiet", "--initial-branch", "main"]);
    git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "one"]);
    let host = Arc::new(TestHost {
        memory,
        ..TestHost::default()
    });
    let workbench = open(&root, host.clone());
    let project = workbench
        .add_project(&repo)
        .map(|p| p.id)
        .unwrap_or_else(|e| panic!("{e}"));
    Bench {
        workbench,
        host,
        project,
        root,
    }
}

fn new_thread(project: &str, text: &str, worktree: bool) -> NewThread {
    NewThread {
        name: None,
        project_id: project.into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::Default,
        effort: None,
        via: Via::Nexus,
        provider: None,
        text: text.into(),
        images: vec![],
        worktree: worktree.then(NewWorktree::default),
        parent: None,
        orchestration: false,
        fast: false,
    }
}

async fn wait_for(workbench: &Workbench, id: &str, done: impl Fn(&[StoredEvent]) -> bool) -> Vec<StoredEvent> {
    for _ in 0..400 {
        let events = workbench.events(id, 0).unwrap_or_default();
        if done(&events) {
            return events;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("timed out; events: {:#?}", workbench.events(id, 0).unwrap_or_default());
}

fn turn_ended(events: &[StoredEvent]) -> bool {
    events.iter().any(|e| matches!(e.event, WbEvent::TurnEnd { .. }))
}

/// The events that matter here, in order; the setup's updates while it runs count as one.
fn kinds(events: &[StoredEvent]) -> Vec<&'static str> {
    let mut kinds: Vec<&'static str> = events
        .iter()
        .map(|e| match &e.event {
            WbEvent::User { .. } => "user",
            WbEvent::Setup { status, .. } => match status {
                SetupStatus::Running => "setup",
                _ => "setupEnd",
            },
            WbEvent::TurnStart { .. } => "turnStart",
            WbEvent::TurnEnd { .. } => "turnEnd",
            _ => "other",
        })
        .filter(|kind| *kind != "other")
        .collect();
    kinds.dedup();
    kinds
}

/// Everything the setup said, in order, from all of its events.
fn setup_output(events: &[StoredEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match &e.event {
            WbEvent::Setup { output, .. } => Some(output.as_str()),
            _ => None,
        })
        .collect()
}

fn setup_end(events: &[StoredEvent]) -> Option<(SetupStatus, Option<i32>)> {
    events.iter().rev().find_map(|e| match &e.event {
        WbEvent::Setup { status, exit_code, .. } if *status != SetupStatus::Running => Some((*status, *exit_code)),
        _ => None,
    })
}

#[tokio::test]
async fn runs_the_setup_script_in_the_new_worktree_before_the_first_turn() {
    let b = bench("ok");
    let script = script(
        "echo installing; echo \"$NEXUS_PROJECT_ROOT\" > from-setup.txt",
        "echo installing& echo %NEXUS_PROJECT_ROOT%> from-setup.txt",
    );
    let saved = b
        .workbench
        .set_project_setup(&b.project, Some(&format!("  {script}\n")))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(saved.as_deref(), Some(script));
    assert_eq!(b.workbench.project_setup(&b.project).ok().flatten(), saved);

    let created = b
        .workbench
        .create_thread(new_thread(&b.project, "Fix the login bug", true))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let worktree = created.worktree.clone().unwrap_or_else(|| panic!("a worktree"));
    let events = wait_for(&b.workbench, &created.id, turn_ended).await;

    // The setup shows first, the message right after it, and the agent starts only once the setup ended.
    assert_eq!(kinds(&events), ["setup", "user", "setupEnd", "turnStart", "turnEnd"]);
    assert_eq!(setup_end(&events), Some((SetupStatus::Done, Some(0))));
    assert!(setup_output(&events).contains("installing"), "{events:#?}");
    let WbEvent::Setup { command, .. } = &events[0].event else {
        panic!("not the setup")
    };
    assert_eq!(command, saved.as_deref().unwrap_or_default());
    // It ran in the worktree, and knew where the project's own folder is.
    let written = std::fs::read_to_string(Path::new(&worktree.path).join("from-setup.txt")).unwrap_or_default();
    assert_eq!(written.trim(), b.root.join("repo").to_string_lossy());

    // A session in the project's own folder has nothing to set up.
    let plain = b
        .workbench
        .create_thread(new_thread(&b.project, "elsewhere", false))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let events = wait_for(&b.workbench, &plain.id, turn_ended).await;
    assert_eq!(kinds(&events), ["user", "turnStart", "turnEnd"]);

    // Cleared: new worktrees start without it.
    assert_eq!(b.workbench.set_project_setup(&b.project, Some("  ")).ok(), Some(None));
    assert_eq!(b.workbench.project_setup(&b.project).ok(), Some(None));
    let _ = std::fs::remove_dir_all(&b.root);
}

#[tokio::test]
async fn a_gateway_project_s_own_copy_sets_up_its_folder_not_its_worktrees() {
    use nexus_workbench::default_setup::{LocalSetup, SCRIPT};
    let b = bench("default");
    // A plain project with no script runs nothing.
    assert_eq!(b.workbench.local_setup(&b.project).ok(), Some(LocalSetup::None));
    // The person put the folder in a Gateway project: it is that project's own copy.
    b.workbench
        .set_project_links(
            "gw|org",
            &[nexus_workbench::project_links::ProjectLink {
                gateway_project_id: "shop".into(),
                repo_key: String::new(),
                local_project_id: b.project.clone(),
                manual: true,
                linked_at: 1,
                rev: 0,
            }],
            &[],
        )
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(b.workbench.local_setup(&b.project).ok(), Some(LocalSetup::Default));
    assert_eq!(
        LocalSetup::Default.script(),
        Some(SCRIPT),
        "the same default as the cloud"
    );
    // A saved script runs instead; clearing it brings the default back. The default itself is never saved.
    b.workbench
        .set_project_setup(&b.project, Some("true"))
        .unwrap_or_else(|e| panic!("{e}"));
    // Its setup runs in the folder (`folder_setup`), never in a session's worktree, even with a script saved.
    let created = b
        .workbench
        .create_thread(new_thread(&b.project, "Go", true))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let events = wait_for(&b.workbench, &created.id, turn_ended).await;
    assert_eq!(kinds(&events), ["user", "turnStart", "turnEnd"]);
    assert_eq!(
        b.workbench.local_setup(&b.project).ok(),
        Some(LocalSetup::Saved("true".into()))
    );
    b.workbench
        .set_project_setup(&b.project, None)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(b.workbench.project_setup(&b.project).ok(), Some(None));
    assert_eq!(b.workbench.local_setup(&b.project).ok(), Some(LocalSetup::Default));
    let _ = std::fs::remove_dir_all(&b.root);
}

#[cfg(unix)]
#[test]
fn a_folder_keeps_its_last_setup_run_until_its_project_goes() {
    use nexus_workbench::folder_setup::{self, FolderRun};
    let root = std::env::temp_dir().join(format!("nexus-workbench-folder-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = root.join("shop");
    std::fs::create_dir_all(&folder).unwrap_or_else(|e| panic!("{e}"));
    let store = Store::open(&root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let project = store.add_project(&folder, 1).unwrap_or_else(|e| panic!("{e}"));
    let path = project.path.clone();
    assert_eq!(store.project_at(&path).ok().flatten(), Some(project.id.clone()));
    assert_eq!(store.folder_setup_run(&path).ok(), Some(None), "not run yet");
    let run = folder_setup::run(&folder, "echo ran; exit 2");
    store
        .set_folder_setup_run(&path, &run)
        .unwrap_or_else(|e| panic!("{e}"));
    let kept: Option<FolderRun> = store.folder_setup_run(&path).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(kept.as_ref(), Some(&run));
    assert!(kept.is_some_and(|run| run.failed() && run.exit_code == Some(2) && run.log.contains("ran")));
    // Run again replaces it.
    let again = folder_setup::run(&folder, "true");
    store
        .set_folder_setup_run(&path, &again)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        store.folder_setup_run(&path).ok().flatten().map(|run| run.status),
        Some(SetupStatus::Done)
    );
    // The folder's project goes, and its run with it.
    store.remove_project(&project.id).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(store.folder_setup_run(&path).ok(), Some(None));
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_failed_setup_is_shown_and_the_agent_starts_anyway() {
    let b = bench("fail");
    b.workbench
        .set_project_setup(
            &b.project,
            Some(script(
                "echo missing-tool >&2; exit 3",
                "echo missing-tool 1>&2& exit 3",
            )),
        )
        .unwrap_or_else(|e| panic!("{e}"));
    let created = b
        .workbench
        .create_thread(new_thread(&b.project, "Go", true))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let events = wait_for(&b.workbench, &created.id, turn_ended).await;
    assert_eq!(setup_end(&events), Some((SetupStatus::Failed, Some(3))));
    assert!(setup_output(&events).contains("missing-tool"), "{events:#?}");
    assert_eq!(kinds(&events), ["setup", "user", "setupEnd", "turnStart", "turnEnd"]);
    let completed = events.iter().any(|e| {
        matches!(
            e.event,
            WbEvent::TurnEnd {
                status: TurnStatus::Completed,
                ..
            }
        )
    });
    assert!(completed, "{events:#?}");

    // A message sent while the setup runs waits for it too, behind the first.
    b.workbench
        .set_project_setup(
            &b.project,
            Some(script("sleep 1; echo slow", "ping -n 2 127.0.0.1 >nul& echo slow")),
        )
        .unwrap_or_else(|e| panic!("{e}"));
    let created = b
        .workbench
        .create_thread(new_thread(&b.project, "First", true))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    // Setup is registered before the queued first message runs, leaving no restart gap.
    assert!(b.workbench.reserve_update_restart().is_err());
    wait_for(&b.workbench, &created.id, |e| kinds(e).contains(&"user")).await;
    // Several messages wait together: all are released when the setup ends, and must reach the agent as sent.
    for text in ["Second", "Third"] {
        b.workbench
            .send(&created.id, text)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let events = wait_for(&b.workbench, &created.id, |e| {
        e.iter().filter(|e| matches!(e.event, WbEvent::TurnEnd { .. })).count() == 3
    })
    .await;
    // The order the agent read them in (the log's order is the order they were sent, which proves nothing here).
    // Each session writes its own file, and the directory lists them in no fixed order, so pick this session's
    // file by its content (the one that starts with "First") instead of by position.
    let sessions: Vec<Vec<String>> = std::fs::read_dir(b.root.join("memory"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "prompts"))
        .map(|entry| {
            std::fs::read_to_string(entry.path())
                .unwrap_or_default()
                .lines()
                .map(String::from)
                .collect()
        })
        .collect();
    let read = sessions
        .iter()
        .find(|lines| lines.first().is_some_and(|line| line == "First"))
        .unwrap_or_else(|| panic!("no session read \"First\" first: {sessions:#?}"));
    assert_eq!(read[1..], ["Second", "Third"]);
    let users: Vec<&str> = events
        .iter()
        .filter_map(|e| match &e.event {
            WbEvent::User { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(users, ["First", "Second", "Third"]);
    let order = kinds(&events);
    let ended = order.iter().position(|k| *k == "setupEnd");
    let started = order.iter().position(|k| *k == "turnStart");
    assert!(ended < started, "{order:?}");
    let _ = std::fs::remove_dir_all(&b.root);
}

#[tokio::test]
async fn a_stopped_setup_lets_the_waiting_messages_through() {
    let b = bench("stop");
    b.workbench
        .set_project_setup(
            &b.project,
            Some(script("echo begun; sleep 60", "echo begun& ping -n 61 127.0.0.1 >nul")),
        )
        .unwrap_or_else(|e| panic!("{e}"));
    let created = b
        .workbench
        .create_thread(new_thread(&b.project, "First", true))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    wait_for(&b.workbench, &created.id, |e| setup_output(e).contains("begun")).await;
    assert!(b.workbench.stop_setup(&created.id));
    let events = wait_for(&b.workbench, &created.id, turn_ended).await;
    assert_eq!(setup_end(&events), Some((SetupStatus::Stopped, None)));
    // The waiting message reached the agent once the setup ended, and the turn ran.
    let order = kinds(&events);
    assert!(order.ends_with(&["setupEnd", "turnStart", "turnEnd"]), "{order:?}");
    // Ended: nothing left to stop.
    assert!(!b.workbench.stop_setup(&created.id));
    let _ = std::fs::remove_dir_all(&b.root);
}

#[tokio::test]
async fn a_setup_cut_short_by_quitting_ends_as_failed_on_the_next_start() {
    let root = std::env::temp_dir().join(format!("nexus-workbench-setup-quit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::create_dir_all(&root);
    let store = Store::open(&root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let setup = |id: &str, status| WbEvent::Setup {
        id: id.into(),
        command: "npm ci".into(),
        status,
        output: String::new(),
        exit_code: None,
        duration_ms: None,
    };
    // One setup quit during, one that ended.
    for (thread, id, status) in [
        ("t1", "setup_t1", SetupStatus::Running),
        ("t2", "setup_t2", SetupStatus::Running),
        ("t2", "setup_t2", SetupStatus::Done),
    ] {
        store
            .append(thread, 1, &setup(id, status))
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let host = Arc::new(TestHost::default());
    let workbench = Workbench::new(
        store,
        host,
        Config {
            shell: nexus_workbench::process::Shell::sh(),
            ..Config::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let ends = |thread: &str| setup_end(&workbench.events(thread, 0).unwrap_or_default());
    assert_eq!(ends("t1"), Some((SetupStatus::Failed, None)));
    assert_eq!(ends("t2"), Some((SetupStatus::Done, None)));
    let _ = std::fs::remove_dir_all(&root);
}

/// A setup script that runs until the test calls [`end_setup`].
fn until_told() -> &'static str {
    script(
        "until [ -e \"$NEXUS_PROJECT_ROOT/../go\" ]; do sleep 0.05; done",
        "powershell -NoProfile -Command \"while (!(Test-Path ($env:NEXUS_PROJECT_ROOT + '\\..\\go'))) { Start-Sleep -Milliseconds 50 }\"",
    )
}

fn end_setup(root: &Path) {
    std::fs::write(root.join("go"), "").unwrap_or_else(|e| panic!("{e}"));
}

/// The core protocol's `createSession` in a new worktree, always with the same key: the session and its first turn.
async fn start(workbench: &Workbench, root: &Path, project: &str) -> (String, String) {
    let args = serde_json::json!({
        "project": project, "agent": "claude", "text": "First", "worktree": true, "idempotencyKey": "k-1",
    });
    let args: CreateSessionArgs = serde_json::from_value(args).unwrap_or_else(|e| panic!("{e}"));
    let api = crate::api::api_for(workbench.clone(), root.join("home"));
    // A start that waits for the setup never answers here.
    let started = match tokio::time::timeout(Duration::from_secs(20), api.create_session(args)).await {
        Ok(Ok(started)) => started,
        other => panic!("{other:?}"),
    };
    (started.session, started.turn)
}

async fn state(workbench: &Workbench, session: &str, turn: &str) -> TurnState {
    let args = GetTurnArgs {
        session: session.into(),
        turn: turn.into(),
        offset: None,
        wait_ms: None,
    };
    let turn = workbench.turn(&args, &Default::default()).await;
    turn.unwrap_or_else(|e| panic!("{e:?}")).state
}

/// The words of the person's messages, and the turns that started, in the log's order.
fn said_and_started(events: &[StoredEvent]) -> (Vec<&str>, Vec<&str>) {
    let said = events.iter().filter_map(|e| match &e.event {
        WbEvent::User { text, .. } => Some(text.as_str()),
        _ => None,
    });
    let started = events.iter().filter_map(|e| match &e.event {
        WbEvent::TurnStart { turn_id } => Some(turn_id.as_str()),
        _ => None,
    });
    (said.collect(), started.collect())
}

#[tokio::test]
async fn a_start_answers_while_the_setup_runs_and_its_message_goes_once() {
    let b = bench("answers");
    b.workbench
        .set_project_setup(&b.project, Some(until_told()))
        .unwrap_or_else(|e| panic!("{e}"));
    let (session, turn) = start(&b.workbench, &b.root, &b.project).await;
    assert_eq!(state(&b.workbench, &session, &turn).await, TurnState::Queued);
    // The answer was lost, so the app asks again while the setup still runs.
    let again = start(&b.workbench, &b.root, &b.project).await;
    assert_eq!(again, (session.clone(), turn.clone()));

    end_setup(&b.root);
    let events = wait_for(&b.workbench, &session, turn_ended).await;
    assert_eq!(said_and_started(&events), (vec!["First"], vec![turn.as_str()]));
    assert_eq!(state(&b.workbench, &session, &turn).await, TurnState::Done);
    assert_eq!(start(&b.workbench, &b.root, &b.project).await, again);
    assert_eq!(b.workbench.threads().map(|threads| threads.len()), Ok(1));
    let _ = std::fs::remove_dir_all(&b.root);
}

#[test]
fn an_engine_that_restarts_during_the_setup_keeps_the_message_and_finds_the_session() {
    let runtime = || {
        let mut runtime = tokio::runtime::Builder::new_current_thread();
        runtime.enable_all().build().unwrap_or_else(|e| panic!("{e}"))
    };
    let first = runtime();
    let (b, began) = first.block_on(async {
        let b = bench("restart");
        b.workbench
            .set_project_setup(&b.project, Some(until_told()))
            .unwrap_or_else(|e| panic!("{e}"));
        let began = start(&b.workbench, &b.root, &b.project).await;
        (b, began)
    });
    // The engine dies: nothing that it did goes on.
    drop(first);
    end_setup(&b.root);

    runtime().block_on(async {
        let workbench = open(&b.root, b.host.clone());
        let (session, turn) = began.clone();
        assert_eq!(start(&workbench, &b.root, &b.project).await, began);
        assert_eq!(workbench.threads().map(|threads| threads.len()), Ok(1));
        assert_eq!(state(&workbench, &session, &turn).await, TurnState::Queued);

        // The person goes on, as with every message that a restart kept.
        let events = workbench.events(&session, 0).unwrap_or_default();
        let message = events.iter().find(|e| matches!(e.event, WbEvent::User { .. }));
        let seq = message.map(|e| e.seq).unwrap_or_default();
        workbench.queue_steer(&session, seq).unwrap_or_else(|e| panic!("{e}"));
        let events = wait_for(&workbench, &session, turn_ended).await;
        assert_eq!(said_and_started(&events), (vec!["First"], vec![turn.as_str()]));
    });
    let _ = std::fs::remove_dir_all(&b.root);
}

/// No run has the message yet, so the Stop finds no run.
#[tokio::test]
async fn a_stop_during_the_setup_holds_the_message_until_the_person_goes_on() {
    let b = bench("stopped");
    b.workbench
        .set_project_setup(&b.project, Some(until_told()))
        .unwrap_or_else(|e| panic!("{e}"));
    let (session, turn) = start(&b.workbench, &b.root, &b.project).await;
    b.workbench.interrupt(&session).unwrap_or_else(|e| panic!("{e}"));
    end_setup(&b.root);
    let held = |e: &StoredEvent| match e.event {
        WbEvent::QueueNoticeHold { seq, held: true } => Some(seq),
        _ => None,
    };
    let events = wait_for(&b.workbench, &session, |events| {
        events.iter().any(|e| held(e).is_some())
    })
    .await;
    assert_eq!(said_and_started(&events), (vec!["First"], vec![]));
    assert_eq!(state(&b.workbench, &session, &turn).await, TurnState::Queued);

    let seq = events.iter().find_map(held).unwrap_or_default();
    b.workbench.queue_steer(&session, seq).unwrap_or_else(|e| panic!("{e}"));
    let events = wait_for(&b.workbench, &session, turn_ended).await;
    assert_eq!(said_and_started(&events), (vec!["First"], vec![turn.as_str()]));
    let _ = std::fs::remove_dir_all(&b.root);
}

#[tokio::test]
async fn a_first_message_that_cannot_go_after_the_setup_is_kept() {
    let b = bench("kept");
    b.workbench
        .set_project_setup(&b.project, Some(until_told()))
        .unwrap_or_else(|e| panic!("{e}"));
    let (session, turn) = start(&b.workbench, &b.root, &b.project).await;
    b.workbench.remove_project(&b.project).unwrap_or_else(|e| panic!("{e}"));
    end_setup(&b.root);
    let events = wait_for(&b.workbench, &session, |events| {
        let refused = |e: &StoredEvent| matches!(&e.event, WbEvent::Error { text, .. } if text.contains("project"));
        events.iter().any(refused)
    })
    .await;
    assert_eq!(said_and_started(&events), (vec!["First"], vec![]));
    assert_eq!(state(&b.workbench, &session, &turn).await, TurnState::Queued);
    // The setup ends before the test does. Ending the test's runtime would stop only its shell: on Windows, the
    // PowerShell under `cmd` would keep the output open, and the runtime would wait for it.
    wait_for(&b.workbench, &session, |events| setup_end(events).is_some()).await;
    let _ = std::fs::remove_dir_all(&b.root);
}

/// Every prompt the agents were given.
fn prompts(root: &Path) -> Vec<String> {
    let files = std::fs::read_dir(root.join("memory")).into_iter().flatten().flatten();
    files
        .filter(|file| file.path().extension().is_some_and(|ext| ext == "prompts"))
        .flat_map(|file| {
            let said = std::fs::read_to_string(file.path()).unwrap_or_default();
            said.lines().map(String::from).collect::<Vec<_>>()
        })
        .collect()
}

/// The person archives the session while a message waits for the setup, so the message is refused after it was logged.
/// The sender still has it, and sends it again with the same id.
#[tokio::test]
async fn a_message_refused_after_the_setup_reaches_the_agent_when_sent_again_with_its_id() {
    let b = bench("refused");
    b.workbench
        .set_project_setup(&b.project, Some(until_told()))
        .unwrap_or_else(|e| panic!("{e}"));
    let (session, _) = start(&b.workbench, &b.root, &b.project).await;
    // The first message's own task gets in line for the setup: it would bring an archived session back.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let send = || {
        b.workbench
            .send_message_once(&session, "Second", vec![], "", false, Some("m-1"))
    };
    let archive = async {
        wait_for(&b.workbench, &session, |events| {
            said_and_started(events).0.contains(&"Second")
        })
        .await;
        let patch = ThreadPatch {
            archived: Some(true),
            ..Default::default()
        };
        b.workbench.update(&session, patch).unwrap_or_else(|e| panic!("{e}"));
        end_setup(&b.root);
    };
    let (refused, ()) = tokio::join!(send(), archive);
    assert!(refused.is_err(), "an archived session starts no agent");
    assert!(!prompts(&b.root).contains(&"Second".to_string()));

    send().await.unwrap_or_else(|e| panic!("{e}"));
    let given = |_: &[StoredEvent]| prompts(&b.root).iter().any(|prompt| prompt == "Second");
    wait_for(&b.workbench, &session, given).await;
    // Sent once more, it is the same message.
    send().await.unwrap_or_else(|e| panic!("{e}"));
    let events = b.workbench.events(&session, 0).unwrap_or_default();
    let rows = said_and_started(&events).0.into_iter().filter(|text| *text == "Second");
    assert_eq!(rows.count(), 2, "the refused row and the one the agent got");
    let _ = std::fs::remove_dir_all(&b.root);
}
