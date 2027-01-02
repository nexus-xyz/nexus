//! A session Gateway owns: each input (`messageId`) is one turn, marked with `inputId` on its row and its turn, given
//! one last end, and reported by `wb_message_status`, also across a host stop. Any other session stays as it was.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_workbench::event::{PermissionMode, SessionAgent, Usage, Via};
use nexus_workbench::gateway_owned::{self, Origin};
use nexus_workbench::process::Spawn;
use nexus_workbench::store::Store;
use nexus_workbench::{Config, Emit, Host, Launch, LaunchRequest, NewThread, ProcessEnd, Workbench};
use serde_json::{Value, json};

pub(crate) struct TestHost {
    memory: PathBuf,
}

impl Host for TestHost {
    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch, String>> {
        let env = [("FAKE_CODEX_DIR".to_string(), self.memory.to_string_lossy().into_owned())]
            .into_iter()
            .collect();
        Box::pin(async move {
            Ok(Launch {
                session_mcp: Default::default(),
                attribution: None,
                spawn: Spawn {
                    program: PathBuf::from(env!("CARGO_BIN_EXE_fake-codex")),
                    args: request.args,
                    env,
                    cwd: request.cwd,
                },
                nexus_session: Some("ns_1".into()),
                subscription_usage: None,
                local_run: None,
                local_provider: None,
                model: None,
            })
        })
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        Some(0.0)
    }

    fn emit(&self, _: Emit) {}
}

pub(crate) struct Setup {
    pub(crate) host: Arc<TestHost>,
    pub(crate) root: PathBuf,
    pub(crate) project: String,
}

impl Setup {
    pub(crate) fn new(name: &str) -> (Setup, Workbench) {
        let root = std::env::temp_dir().join(format!("nexus-workbench-bot-turns-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let repo = root.join("repo");
        let memory = root.join("memory");
        let _ = std::fs::create_dir_all(&repo);
        let _ = std::fs::create_dir_all(&memory);
        let mut setup = Setup {
            host: Arc::new(TestHost { memory }),
            root,
            project: String::new(),
        };
        let workbench = setup.open(false);
        setup.project = workbench.add_project(&repo).map(|p| p.id).unwrap_or_default();
        (setup, workbench)
    }

    /// A workbench on the store, as a host that starts (again).
    pub(crate) fn open(&self, resume_cut_turns: bool) -> Workbench {
        self.open_in("gw|org", resume_cut_turns)
    }

    /// [`Setup::open`] in `scope`: a service that starts before it knows whose sessions to show.
    pub(crate) fn open_in(&self, scope: &str, resume_cut_turns: bool) -> Workbench {
        let store = Store::open(&self.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
        let config = Config {
            scope: scope.into(),
            worktrees: Some(self.root.join("worktrees")),
            shell: nexus_workbench::process::Shell::sh(),
            resume_cut_turns,
            terminal: true,
            ..Config::default()
        };
        Workbench::new(store, self.host.clone(), config).unwrap_or_else(|e| panic!("{e}"))
    }

    /// A session whose first message `text` ran to its end, which Gateway then owns.
    pub(crate) async fn owned(&self, workbench: &Workbench) -> String {
        let id = self.session(workbench).await;
        workbench.set_gateway_owner(&id).unwrap_or_else(|e| panic!("{e}"));
        id
    }

    /// A session whose first message ran to its end.
    pub(crate) async fn session(&self, workbench: &Workbench) -> String {
        let id = workbench
            .create_thread(NewThread {
                name: None,
                project_id: self.project.clone(),
                agent: SessionAgent::Codex,
                model: None,
                permission_mode: PermissionMode::Default,
                effort: None,
                via: Via::Nexus,
                provider: None,
                text: "Hello".into(),
                images: vec![],
                worktree: None,
                parent: None,
                orchestration: false,
                fast: false,
            })
            .await
            .map(|t| t.id)
            .unwrap_or_else(|e| panic!("{e}"));
        wait_for(self, &id, |rows| ends(rows).len() == 1).await;
        id
    }

    /// Session `id`'s rows as stored, the bodies a history upload sends.
    pub(crate) fn rows(&self, id: &str) -> Vec<Value> {
        let store = Store::open_reading(&self.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
        store
            .reader()
            .event_texts_after(id, 0, 10_000)
            .unwrap_or_else(|e| panic!("{e}"))
            .into_iter()
            .map(|row| serde_json::from_str(&row.body).unwrap_or_else(|e| panic!("{e}")))
            .collect()
    }
}

pub(crate) async fn send(
    workbench: &Workbench,
    id: &str,
    text: &str,
    queued: bool,
    message_id: &str,
) -> Result<(), String> {
    // As Gateway's own stream sends it: the only writer a session Gateway owns admits.
    let sent = workbench.send_message_once(id, text, vec![], "", queued, Some(message_id));
    gateway_owned::scoped(Origin::Gateway, sent)
        .await
        .map_err(|e| e.to_string())
}

pub(crate) async fn wait_for(s: &Setup, id: &str, done: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    for _ in 0..400 {
        let rows = s.rows(id);
        if done(&rows) {
            return rows;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("timed out; rows: {:#?}", s.rows(id));
}

pub(crate) fn of_kind<'a>(rows: &'a [Value], kind: &str) -> Vec<&'a Value> {
    rows.iter().filter(|row| row["kind"] == kind).collect()
}

pub(crate) fn ends(rows: &[Value]) -> Vec<&Value> {
    of_kind(rows, "turnEnd")
}

/// What the turn rows say of their inputs: (kind, inputId, cut, reason), for each mark.
pub(crate) fn marks(rows: &[Value]) -> Vec<(String, Value, Value, Value)> {
    rows.iter()
        .filter(|row| row.get("inputId").is_some())
        .map(|row| {
            let field = |key: &str| row.get(key).cloned().unwrap_or(Value::Null);
            (
                row["kind"].as_str().unwrap_or_default().to_string(),
                field("inputId"),
                field("cut"),
                field("reason"),
            )
        })
        .collect()
}

pub(crate) fn mark(kind: &str, input: &str, cut: Option<bool>, reason: Option<&str>) -> (String, Value, Value, Value) {
    (kind.into(), json!(input), json!(cut), json!(reason))
}

/// One input sent twice is one row and one turn, both marked with its id, and its receipt goes queued → accepted →
/// ended.
#[tokio::test]
async fn a_gateway_input_is_one_marked_turn_with_a_receipt() {
    let (s, workbench) = Setup::new("one-turn");
    let id = s.owned(&workbench).await;
    let status = |message| {
        workbench
            .input_status(&id, message, false)
            .unwrap_or_else(|e| panic!("{e}"))
    };
    assert_eq!(status("m_1"), json!({ "state": "unknown" }));

    send(&workbench, &id, "Go on", false, "m_1").await.expect("send");
    send(&workbench, &id, "Go on", false, "m_1").await.expect("again");
    wait_for(&s, &id, |rows| ends(rows).len() == 2).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let rows = s.rows(&id);
    assert_eq!(of_kind(&rows, "user").len(), 2, "Hello and one Go on");
    assert_eq!(of_kind(&rows, "turnStart").len(), 2);
    assert_eq!(
        marks(&rows),
        [
            mark("user", "m_1", None, None),
            mark("turnStart", "m_1", None, None),
            mark("turnEnd", "m_1", Some(false), None),
        ]
    );
    let ended = status("m_1");
    assert_eq!(
        (&ended["state"], &ended["status"]),
        (&json!("ended"), &json!("completed")),
        "{ended}"
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// `cancelIfUnknown` on an input the host never saw cancels it for good: a late delivery of it is refused, and runs
/// nothing.
#[tokio::test]
async fn an_input_cancelled_while_unknown_is_refused_when_it_arrives() {
    let (s, workbench) = Setup::new("cancel-unknown");
    let id = s.owned(&workbench).await;
    let answer = workbench.input_status(&id, "m_late", true).expect("status");
    assert_eq!(
        (&answer["state"], &answer["reason"]),
        (&json!("cancelled"), &json!("unknown")),
        "{answer}"
    );
    let refused = send(&workbench, &id, "Late", false, "m_late")
        .await
        .expect_err("refused");
    assert!(refused.starts_with("cancelled:"), "{refused}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(of_kind(&s.rows(&id), "user").len(), 1, "only Hello");
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A host stop cuts the input's turn (`cut: true`); the next start resumes it under the same `inputId`, and only the
/// resumed turn's end is the last (`cut: false`).
#[tokio::test]
async fn a_cut_turn_keeps_its_input_id_when_it_resumes() {
    let (s, workbench) = Setup::new("cut-resume");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "slow subagent", false, "m_1")
        .await
        .expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    workbench.shutdown_machine().await;
    drop(workbench);

    let workbench = s.open(true);
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 3).await;
    assert_eq!(
        marks(&rows),
        [
            mark("user", "m_1", None, None),
            mark("turnStart", "m_1", None, None),
            mark("turnEnd", "m_1", Some(true), None),
            mark("turnStart", "m_1", None, None),
            mark("turnEnd", "m_1", Some(false), None),
        ]
    );
    let ended = workbench.input_status(&id, "m_1", false).expect("status");
    assert_eq!(
        (&ended["state"], &ended["status"]),
        (&json!("ended"), &json!("completed")),
        "{ended}"
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A cut turn the next start does not resume still gets its input's last end, saying why.
#[tokio::test]
async fn a_cut_turn_that_does_not_resume_gets_a_last_end() {
    let (s, workbench) = Setup::new("cut-unresumed");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "slow", false, "m_1").await.expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    workbench.shutdown_machine().await;
    drop(workbench);

    let workbench = s.open(false);
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 3).await;
    assert_eq!(
        marks(&rows)[2..],
        [
            mark("turnEnd", "m_1", Some(true), None),
            mark("turnEnd", "m_1", Some(false), Some("not_resumed")),
        ]
    );
    let ended = workbench.input_status(&id, "m_1", false).expect("status");
    assert_eq!(
        (&ended["state"], &ended["reason"]),
        (&json!("ended"), &json!("not_resumed")),
        "{ended}"
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A service that starts in another scope leaves the cut turn alone: the pass for the session's own scope resumes it,
/// and a second pass for that scope does not end it as not resumed while it runs.
#[tokio::test]
async fn a_cut_turn_waits_for_its_own_scope_to_resume() {
    let (s, workbench) = Setup::new("cut-scope");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "slow subagent", false, "m_1")
        .await
        .expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    workbench.shutdown_machine().await;
    drop(workbench);

    let workbench = s.open_in("local", true);
    tokio::time::sleep(Duration::from_millis(200)).await;
    workbench.set_scope("gw|org");
    workbench.resume_cut_turns();
    workbench.resume_cut_turns();
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 3).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        marks(&s.rows(&id)),
        [
            mark("user", "m_1", None, None),
            mark("turnStart", "m_1", None, None),
            mark("turnEnd", "m_1", Some(true), None),
            mark("turnStart", "m_1", None, None),
            mark("turnEnd", "m_1", Some(false), None),
        ],
        "{rows:#?}"
    );
    let ended = workbench.input_status(&id, "m_1", false).expect("status");
    assert_eq!(
        (&ended["state"], &ended["status"]),
        (&json!("ended"), &json!("completed")),
        "{ended}"
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A cut turn of a scope the host never enters gets its input's last end once it is too old to resume; a fresh one
/// still waits for its own scope.
#[tokio::test]
async fn a_cut_turn_too_old_to_resume_settles_in_any_scope() {
    let (s, workbench) = Setup::new("cut-stale");
    let old = s.owned(&workbench).await;
    let fresh = s.owned(&workbench).await;
    send(&workbench, &old, "slow", false, "m_old").await.expect("send");
    send(&workbench, &fresh, "slow", false, "m_fresh").await.expect("send");
    for id in [&old, &fresh] {
        wait_for(&s, id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    workbench.shutdown_machine().await;
    drop(workbench);
    // The old turn was cut three hours ago.
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("connection");
    db.execute(
        "update message_receipts set updated_at = updated_at - ?2 where thread_id = ?1",
        rusqlite::params![old, 3 * 60 * 60 * 1000],
    )
    .expect("age the cut");
    drop(db);

    let workbench = s.open_in("local", true);
    let rows = wait_for(&s, &old, |rows| ends(rows).len() == 3).await;
    assert_eq!(
        marks(&rows)[2..],
        [
            mark("turnEnd", "m_old", Some(true), None),
            mark("turnEnd", "m_old", Some(false), Some("not_resumed")),
        ]
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(ends(&s.rows(&fresh)).len(), 2, "the fresh cut turn has no last end yet");
    let waiting = workbench.input_status(&fresh, "m_fresh", false).expect("status");
    assert_eq!(waiting["cut"], json!(true), "{waiting}");
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A crash mid-turn resumes by itself: the resumed turn carries the input on.
#[tokio::test]
async fn a_crashed_turn_keeps_its_input_id_when_it_resumes() {
    let (s, workbench) = Setup::new("crash-resume");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "crash now", false, "m_1").await.expect("send");
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 3).await;
    assert_eq!(
        marks(&rows),
        [
            mark("user", "m_1", None, None),
            mark("turnStart", "m_1", None, None),
            mark("turnEnd", "m_1", Some(true), None),
            mark("turnStart", "m_1", None, None),
            mark("turnEnd", "m_1", Some(false), None),
        ]
    );
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// An input queued behind a turn that a stop drops is cancelled, with a last end saying so; it is not sent again.
#[tokio::test]
async fn a_dropped_input_is_cancelled_with_a_last_end() {
    let (s, workbench) = Setup::new("dropped");
    let id = s.owned(&workbench).await;
    send(&workbench, &id, "slow", false, "m_1").await.expect("send");
    wait_for(&s, &id, |rows| of_kind(rows, "turnStart").len() == 2).await;
    send(&workbench, &id, "after", true, "m_2").await.expect("queue");
    tokio::time::sleep(Duration::from_millis(200)).await;
    workbench.shutdown().await;
    drop(workbench);

    let workbench = s.open(false);
    let rows = wait_for(&s, &id, |rows| {
        marks(rows).contains(&mark("turnEnd", "m_2", Some(false), Some("dropped")))
    })
    .await;
    assert!(of_kind(&rows, "queueDropped").len() == 1, "{rows:#?}");
    let dropped = workbench.input_status(&id, "m_2", false).expect("status");
    assert_eq!(
        (&dropped["state"], &dropped["reason"]),
        (&json!("cancelled"), &json!("dropped")),
        "{dropped}"
    );
    let refused = send(&workbench, &id, "after", false, "m_2").await.expect_err("refused");
    assert!(refused.starts_with("cancelled:"), "{refused}");
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A session Gateway does not own, sent ids as the desktop sends them, keeps no receipt and no mark.
#[tokio::test]
async fn a_session_gateway_does_not_own_is_unchanged() {
    let (s, workbench) = Setup::new("unowned");
    let id = s.session(&workbench).await;
    send(&workbench, &id, "Go on", false, "m_1").await.expect("send");
    let rows = wait_for(&s, &id, |rows| ends(rows).len() == 2).await;
    assert_eq!(marks(&rows), []);
    let refused = workbench
        .input_status(&id, "m_1", true)
        .expect_err("refused")
        .to_string();
    assert!(refused.starts_with("not_gateway_owned:"), "{refused}");
    // Nothing was cancelled: the id is still the dedupe it was.
    send(&workbench, &id, "Go on", false, "m_1").await.expect("again");
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The log says which sessions Gateway owns, so the history task sends their turn markers while the organization
/// keeps no history, and nothing of the others.
#[tokio::test]
async fn the_log_names_the_sessions_gateway_owns() {
    let (s, workbench) = Setup::new("logged-owner");
    let owned = s.owned(&workbench).await;
    let mine = s.session(&workbench).await;
    let store = Store::open_reading(&s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let threads = store.reader().logged_threads().unwrap_or_else(|e| panic!("{e}"));
    let of = |id: &str| {
        threads
            .iter()
            .find(|thread| thread.id == id)
            .map(|thread| thread.gateway_owned)
    };
    assert_eq!((of(&owned), of(&mine)), (Some(true), Some(false)));
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
