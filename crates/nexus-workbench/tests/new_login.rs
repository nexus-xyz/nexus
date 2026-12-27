//! The person picks another plan login for a session that runs (`new_login::changed`): its agent starts again
//! between turns, never during one, and the next message runs on the new login. With the stand-in Claude Code and
//! Codex; each says the login its own process started on.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_workbench::event::{
    PermissionMode, SessionAgent, StoredEvent, ThreadStatus, TurnStatus, Usage, Via, WbEvent,
};
use nexus_workbench::new_login::{self, Answer, Ends, WaitsFor};
use nexus_workbench::process::Spawn;
use nexus_workbench::store::{RowCleaner, Store};
use nexus_workbench::{Config, Emit, Host, Launch, LaunchRequest, NewThread, ProcessEnd, Workbench};

const BOTH: [SessionAgent; 2] = [SessionAgent::Claude, SessionAgent::Codex];

struct TestHost {
    /// The login the next process starts on, as Nexus names it at each start.
    login: Mutex<&'static str>,
    /// Agents wait here while they start.
    starts_slowly: Arc<AtomicBool>,
    /// The agents on the login `second` find no conversation of before.
    forgets: AtomicBool,
    /// How often the host heard that its login is gone.
    gone: AtomicUsize,
    memory: PathBuf,
}

impl Host for TestHost {
    fn plan_login_gone(&self) {
        self.gone.fetch_add(1, Ordering::SeqCst);
    }

    /// Text that says so is not kept.
    fn row_cleaner(&self) -> Option<RowCleaner> {
        Some(Arc::new(|row| {
            Ok(row.contains("not-kept").then(|| row.replace("not-kept", "[gone]")))
        }))
    }

    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch, String>> {
        let login = *self.login.lock().expect("login");
        let mut memory = self.memory.clone();
        if login == "second" && self.forgets.load(Ordering::SeqCst) {
            memory = memory.join("empty");
            std::fs::create_dir_all(&memory).expect("folder");
        }
        let memory = memory.to_string_lossy().into_owned();
        let program = match request.agent {
            SessionAgent::Codex => env!("CARGO_BIN_EXE_fake-codex"),
            _ => env!("CARGO_BIN_EXE_fake-claude"),
        };
        let env = [
            ("FAKE_LOGIN", login.to_string()),
            ("FAKE_CLAUDE_DIR", memory.clone()),
            ("FAKE_CODEX_DIR", memory),
            ("FAKE_CLAUDE_BACKGROUND_MS", "700".into()),
        ];
        let starts_slowly = self.starts_slowly.clone();
        Box::pin(async move {
            while starts_slowly.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            Ok(Launch {
                session_mcp: Default::default(),
                attribution: None,
                spawn: Spawn {
                    program: program.into(),
                    args: request.args,
                    env: env.into_iter().map(|(name, value)| (name.to_string(), value)).collect(),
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

struct Setup {
    host: Arc<TestHost>,
    workbench: Workbench,
    project: String,
    root: PathBuf,
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn setup(name: &str) -> Setup {
    let root = std::env::temp_dir().join(format!("nexus-workbench-new-login-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (repo, memory) = (root.join("repo"), root.join("memory"));
    std::fs::create_dir_all(&repo).expect("repo");
    std::fs::create_dir_all(&memory).expect("memory");
    let host = Arc::new(TestHost {
        login: Mutex::new("first"),
        starts_slowly: Arc::new(AtomicBool::new(false)),
        forgets: AtomicBool::new(false),
        gone: AtomicUsize::new(0),
        memory,
    });
    let config = Config {
        scope: "gw|org".into(),
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    let workbench = Workbench::new(
        Store::open(&root.join("store.db")).expect("store"),
        host.clone(),
        config,
    )
    .expect("workbench");
    let project = workbench.add_project(&repo).expect("project").id;
    Setup {
        host,
        workbench,
        project,
        root,
    }
}

impl Setup {
    async fn start(&self, agent: SessionAgent, via: Via, text: &str) -> String {
        let new = self.new_thread(agent, via, text);
        self.workbench.create_thread(new).await.expect("create").id
    }

    fn new_thread(&self, agent: SessionAgent, via: Via, text: &str) -> NewThread {
        NewThread {
            name: None,
            project_id: self.project.clone(),
            agent,
            model: None,
            permission_mode: PermissionMode::Default,
            effort: None,
            via,
            provider: None,
            text: text.into(),
            images: vec![],
            worktree: None,
            parent: None,
            orchestration: false,
            fast: false,
        }
    }

    /// A session of `agent` on the person's plan, in a turn that runs until [`Self::end_turn`].
    async fn at_work(&self, agent: SessionAgent) -> String {
        let id = self.start(agent, Via::Subscription, "relay").await;
        self.until(&id, |events| {
            events.iter().any(|e| matches!(e.event, WbEvent::Read { .. }))
        })
        .await;
        id
    }

    fn end_turn(&self) {
        std::fs::write(self.host.memory.join("relay"), "END").expect("end the turn");
    }

    /// The person picks the login `second` for session `id`: whether the next message runs on it already.
    fn pick(&self, id: &str) -> bool {
        self.pick_says(id, Ends::BetweenTurns).active
    }

    fn pick_says(&self, id: &str, ends: Ends) -> Answer {
        *self.host.login.lock().expect("login") = "second";
        new_login::changed(&self.workbench, id, ends).expect("told")
    }

    async fn until(&self, id: &str, done: impl Fn(&[StoredEvent]) -> bool) -> Vec<StoredEvent> {
        for _ in 0..600 {
            let events = self.workbench.events(id, 0).expect("events");
            if done(&events) {
                return events;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("timed out: {:#?}", self.workbench.events(id, 0));
    }

    async fn until_ends(&self, id: &str, turns: usize) -> Vec<StoredEvent> {
        self.until(id, |events| ends(events).len() == turns).await
    }

    async fn until_stopped(&self, id: &str) {
        for _ in 0..600 {
            if !self.workbench.is_live(id) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the agent of {id} still runs");
    }

    fn queued(&self, id: &str, text: &str) -> i64 {
        let events = self.workbench.events(id, 0).expect("events");
        let row = events
            .iter()
            .find(|e| matches!(&e.event, WbEvent::User { text: said, .. } if said == text));
        row.expect("the message").seq
    }

    fn status(&self, id: &str) -> ThreadStatus {
        let threads = self.workbench.threads().expect("threads");
        threads.iter().find(|t| t.id == id).expect("the session").status
    }
}

fn ends(events: &[StoredEvent]) -> Vec<TurnStatus> {
    let end = |e: &StoredEvent| match &e.event {
        WbEvent::TurnEnd { status, .. } => Some(*status),
        _ => None,
    };
    events.iter().filter_map(end).collect()
}

/// The logins the agents said, in order.
fn logins(events: &[StoredEvent]) -> Vec<&'static str> {
    let said = |e: &StoredEvent| match &e.event {
        WbEvent::Text { text, .. } if text.contains("Signed in as first.") => Some("first"),
        WbEvent::Text { text, .. } if text.contains("Signed in as second.") => Some("second"),
        _ => None,
    };
    events.iter().filter_map(said).collect()
}

/// Nothing in the log reads as a failure or as a stop by the person.
fn quiet(events: &[StoredEvent]) -> bool {
    !events.iter().any(|e| matches!(e.event, WbEvent::Error { .. }))
}

#[tokio::test]
async fn an_idle_agent_stops_and_the_next_message_runs_on_the_new_login() {
    for agent in BOTH {
        let s = setup(&format!("idle-{agent:?}"));
        let id = s.start(agent, Via::Subscription, "whichlogin").await;
        s.until_ends(&id, 1).await;
        assert!(s.pick(&id), "{agent:?}: the change counts now");
        s.workbench.send(&id, "whichlogin now").await.expect("send");
        let events = s.until_ends(&id, 2).await;
        assert_eq!(logins(&events), ["first", "second"], "{agent:?}");
        assert_eq!(ends(&events), [TurnStatus::Completed; 2]);
        assert!(quiet(&events), "{events:#?}");
        s.workbench.shutdown().await;
    }
}

#[tokio::test]
async fn a_turn_runs_to_its_end_then_the_agent_stops() {
    for agent in BOTH {
        let s = setup(&format!("turn-{agent:?}"));
        let id = s.at_work(agent).await;
        let said = s.pick_says(&id, Ends::BetweenTurns);
        assert_eq!(
            (said.active, said.waits_for),
            (false, Some(WaitsFor::Turn)),
            "{agent:?}"
        );
        s.workbench.reap_idle();
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert!(s.workbench.is_live(&id));
        assert_eq!(s.status(&id), ThreadStatus::Running, "{agent:?}: the turn still runs");
        s.end_turn();
        let events = s.until_ends(&id, 1).await;
        assert_eq!(ends(&events), [TurnStatus::Completed]);
        s.until_stopped(&id).await;
        assert!(
            new_login::changed(&s.workbench, &id, Ends::BetweenTurns)
                .expect("told")
                .active,
            "it counts now"
        );
        s.workbench.send(&id, "whichlogin").await.expect("send");
        let events = s.until_ends(&id, 2).await;
        assert_eq!(logins(&events), ["second"], "{agent:?}");
        assert!(quiet(&events), "{events:#?}");
        s.workbench.shutdown().await;
    }
}

#[tokio::test]
async fn messages_that_wait_behind_the_turn_go_to_the_new_agent_in_order() {
    for agent in BOTH {
        let s = setup(&format!("queue-{agent:?}"));
        let id = s.at_work(agent).await;
        s.workbench.queue(&id, "whichlogin").await.expect("queue");
        assert!(!s.pick(&id));
        s.workbench.queue(&id, "whichlogin again").await.expect("queue");
        s.end_turn();
        let events = s.until_ends(&id, 3).await;
        assert_eq!(ends(&events), [TurnStatus::Completed; 3], "{agent:?}");
        assert_eq!(logins(&events), ["second", "second"], "{agent:?}");
        let read: Vec<i64> = events
            .iter()
            .filter_map(|e| match e.event {
                WbEvent::Read { seq } => Some(seq),
                _ => None,
            })
            .skip(1)
            .collect();
        let (first, last) = (s.queued(&id, "whichlogin"), s.queued(&id, "whichlogin again"));
        assert_eq!(read, [first, last], "{agent:?}: each once, in order");
        assert!(quiet(&events), "{events:#?}");
        s.workbench.shutdown().await;
    }
}

/// The person's Stop holds what waits, as it does without a change of the login.
#[tokio::test]
async fn a_stop_keeps_the_waiting_message_and_the_next_one_runs_on_the_new_login() {
    for agent in BOTH {
        let s = setup(&format!("stop-{agent:?}"));
        let id = s.at_work(agent).await;
        s.workbench
            .queue(&id, "whichlogin of the one that waits")
            .await
            .expect("queue");
        assert!(!s.pick(&id));
        s.workbench.interrupt(&id).expect("stop");
        s.until_ends(&id, 1).await;
        tokio::time::sleep(Duration::from_millis(400)).await;
        let events = s.workbench.events(&id, 0).expect("events");
        assert!(logins(&events).is_empty(), "{agent:?}: nothing goes by itself");
        s.workbench.send(&id, "whichlogin").await.expect("send");
        let events = s.until_ends(&id, 3).await;
        assert_eq!(logins(&events), ["second", "second"], "{agent:?}");
        s.workbench.shutdown().await;
    }
}

/// The turn ends while the person rewrites the waiting message: it goes to the new agent once they are done.
#[tokio::test]
async fn a_message_the_person_rewrites_goes_to_the_new_agent_after() {
    for agent in BOTH {
        let s = setup(&format!("edit-{agent:?}"));
        let id = s.at_work(agent).await;
        s.workbench.queue(&id, "whichlogin").await.expect("queue");
        let seq = s.queued(&id, "whichlogin");
        assert!(!s.pick(&id));
        s.workbench.queue_hold(&id, seq, true).expect("hold");
        s.end_turn();
        s.until_ends(&id, 1).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(ends(&s.workbench.events(&id, 0).expect("events")).len(), 1);
        s.workbench.queue_hold(&id, seq, false).expect("let go");
        let events = s.until_ends(&id, 2).await;
        assert_eq!(logins(&events), ["second"], "{agent:?}");
        s.workbench.shutdown().await;
    }
}

/// Work the agent left in the background would end with it: the agent stays until that work is done.
#[tokio::test]
async fn work_in_the_background_is_not_cut() {
    let s = setup("background");
    let id = s
        .start(SessionAgent::Claude, Via::Subscription, "run it in the background")
        .await;
    s.until_ends(&id, 1).await;
    let said = s.pick_says(&id, Ends::BetweenTurns);
    assert_eq!((said.active, said.waits_for), (false, Some(WaitsFor::Work)));
    s.workbench.reap_idle();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(s.workbench.is_live(&id), "its shell still runs");
    tokio::time::sleep(Duration::from_millis(900)).await;
    s.workbench.reap_idle();
    s.until_stopped(&id).await;
    s.workbench.send(&id, "whichlogin").await.expect("send");
    let events = s.until(&id, |events| !logins(events).is_empty()).await;
    assert_eq!(logins(&events), ["second"]);
    s.workbench.shutdown().await;
}

/// The other sessions of the agent on this machine's login change too. One of the other maker, and one that Nexus
/// pays, go on.
#[tokio::test]
async fn only_agents_on_that_login_stop() {
    let s = setup("others");
    let asked = s.start(SessionAgent::Claude, Via::Subscription, "hello").await;
    let same = s.start(SessionAgent::Claude, Via::Subscription, "hello").await;
    let paid = s.start(SessionAgent::Claude, Via::Nexus, "hello").await;
    let other = s.start(SessionAgent::Codex, Via::Subscription, "hello").await;
    for id in [&asked, &same, &paid, &other] {
        s.until_ends(id, 1).await;
    }
    assert!(s.pick(&asked));
    s.until_stopped(&asked).await;
    s.until_stopped(&same).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(s.workbench.is_live(&paid) && s.workbench.is_live(&other));
    assert!(s.pick(&paid), "a session that Nexus pays has no login to change");
    assert!(s.workbench.is_live(&paid));
    s.workbench.shutdown().await;
}

/// The first message goes at the person's word while they rewrite the second one: the new agent holds the second until
/// they are done.
#[tokio::test]
async fn a_message_being_rewritten_behind_the_first_waits_at_the_new_agent_too() {
    for agent in BOTH {
        let s = setup(&format!("behind-{agent:?}"));
        let id = s.at_work(agent).await;
        for text in ["whichlogin", "whichlogin again"] {
            s.workbench.queue(&id, text).await.expect("queue");
        }
        let (first, second) = (s.queued(&id, "whichlogin"), s.queued(&id, "whichlogin again"));
        assert!(!s.pick(&id));
        s.workbench.queue_hold(&id, second, true).expect("rewrite the second");
        s.end_turn();
        s.until_ends(&id, 1).await;
        s.workbench.queue_steer(&id, first).expect("send the first now");
        s.until_ends(&id, 2).await;
        tokio::time::sleep(Duration::from_millis(400)).await;
        let events = s.workbench.events(&id, 0).expect("events");
        assert_eq!(ends(&events).len(), 2, "{agent:?}: the second waits for its new words");
        s.workbench.queue_hold(&id, second, false).expect("let go");
        let events = s.until_ends(&id, 3).await;
        assert_eq!(logins(&events), ["second", "second"], "{agent:?}");
        s.workbench.shutdown().await;
    }
}

/// `now`, as after a disconnect: each agent on the login ends, in a turn and between turns. What waited behind the turn
/// waits for the person. A session that Nexus pays goes on.
#[tokio::test]
async fn now_ends_every_agent_on_the_login_also_in_a_turn() {
    for agent in BOTH {
        let s = setup(&format!("now-{agent:?}"));
        let idle = s.start(agent, Via::Subscription, "hello").await;
        let paid = s.start(SessionAgent::Claude, Via::Nexus, "hello").await;
        for id in [&idle, &paid] {
            s.until_ends(id, 1).await;
        }
        let id = s.at_work(agent).await;
        s.workbench
            .queue(&id, "whichlogin of the one that waits")
            .await
            .expect("queue");
        let said = s.pick_says(&id, Ends::Now);
        assert_eq!((said.active, said.waits_for), (true, None), "{agent:?}");
        s.until_stopped(&id).await;
        s.until_stopped(&idle).await;
        assert!(s.workbench.is_live(&paid), "{agent:?}: Nexus pays this one");
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert!(!s.workbench.is_live(&id), "{agent:?}: nothing starts it again");
        s.workbench.send(&id, "whichlogin").await.expect("send");
        let events = s.until(&id, |events| logins(events).len() == 2).await;
        assert_eq!(logins(&events), ["second", "second"], "{agent:?}");
        s.workbench.shutdown().await;
    }
}

/// Work in the background keeps the old login, so `now` ends it too.
#[tokio::test]
async fn now_ends_work_in_the_background() {
    let s = setup("now-background");
    let id = s
        .start(SessionAgent::Claude, Via::Subscription, "run it in the background")
        .await;
    s.until_ends(&id, 1).await;
    assert!(!s.pick(&id));
    assert_eq!(
        s.host.gone.load(Ordering::SeqCst),
        0,
        "a pick between turns leaves the host's own"
    );
    assert!(s.pick_says(&id, Ends::Now).active);
    assert_eq!(s.host.gone.load(Ordering::SeqCst), 1);
    assert!(
        new_login::changed(&s.workbench, &id, Ends::BetweenTurns)
            .expect("told")
            .active
    );
    s.until_stopped(&id).await;
    s.workbench.shutdown().await;
}

/// Each row goes through the host's cleaner before it is written, in the log and in the search.
#[tokio::test]
async fn a_row_is_written_as_the_host_cleaned_it() {
    let s = setup("cleaned");
    let id = s
        .start(SessionAgent::Claude, Via::Subscription, "say not-kept please")
        .await;
    s.until_ends(&id, 1).await;
    s.workbench.shutdown().await;
    let db = rusqlite::Connection::open(s.root.join("store.db")).expect("the store");
    let count = |table: &str, column: &str, text: &str| -> i64 {
        let sql = format!("select count(*) from {table} where instr({column}, ?1) > 0");
        db.query_row(&sql, [text], |row| row.get(0)).expect("a count")
    };
    for (table, column) in [("events", "body"), ("events_fts", "text")] {
        assert_eq!(count(table, column, "not-kept"), 0, "{table}");
        assert!(count(table, column, "[gone]") > 0, "{table}");
    }
}

/// `now` for a login that the session left before: only an agent that did not leave yet ends, here with work in the
/// background. One that started since goes on.
#[tokio::test]
async fn an_old_login_ends_only_the_agents_that_did_not_leave_it() {
    let s = setup("old");
    let stays = s
        .start(SessionAgent::Claude, Via::Subscription, "run it in the background")
        .await;
    s.until_ends(&stays, 1).await;
    assert!(!s.pick(&stays));
    let fresh = s.at_work(SessionAgent::Claude).await;
    s.pick_says(&stays, Ends::OldNow);
    s.until_stopped(&stays).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(s.workbench.is_live(&fresh), "it began after the change");
    assert_eq!(s.status(&fresh), ThreadStatus::Running);
    s.workbench.shutdown().await;
}

/// Two agents fail to end cleanly, and each one still ends: the error is told after.
#[tokio::test]
async fn an_agent_that_fails_to_end_holds_back_no_other() {
    let s = setup("fails");
    s.host.starts_slowly.store(true, Ordering::SeqCst);
    for _ in 0..3 {
        let (workbench, new) = (
            s.workbench.clone(),
            s.new_thread(SessionAgent::Claude, Via::Subscription, "hello"),
        );
        nexus_task::spawn(async move { workbench.create_thread(new).await });
    }
    let mut starting: Vec<String> = Vec::new();
    for _ in 0..400 {
        let threads = s.workbench.threads().expect("threads");
        starting = threads.into_iter().map(|thread| thread.id).collect();
        if starting.len() == 3 && starting.iter().all(|id| s.workbench.is_live(id)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(starting.len(), 3);
    // The log takes nothing more, and the end of an agent that still starts is written there.
    let db = rusqlite::Connection::open(s.root.join("store.db")).expect("the store");
    db.busy_timeout(Duration::from_secs(10)).expect("waits");
    db.execute_batch("create trigger full before insert on events begin select raise(abort, 'the disk is full'); end;")
        .expect("full");
    *s.host.login.lock().expect("login") = "second";
    assert!(new_login::changed(&s.workbench, &starting[0], Ends::Now).is_err());
    db.execute_batch("drop trigger full").expect("room again");
    // An agent that was not asked to end would start now, and stay.
    s.host.starts_slowly.store(false, Ordering::SeqCst);
    for id in &starting {
        s.until_stopped(id).await;
    }
    s.workbench.shutdown().await;
}

/// The next agent can't open the conversation: the message that waited for it goes once more, to a fresh one.
#[tokio::test]
async fn a_message_for_the_new_login_survives_a_lost_conversation() {
    let s = setup("lost");
    let id = s.at_work(SessionAgent::Claude).await;
    s.workbench.queue(&id, "whichlogin").await.expect("queue");
    assert!(!s.pick(&id));
    s.host.forgets.store(true, Ordering::SeqCst);
    s.end_turn();
    let lost = |e: &StoredEvent| {
        matches!(&e.event, WbEvent::Notice { text, .. }
            if text == nexus_workbench::resume_recovery::UNRESUMED)
    };
    // The fresh agent works on the message: it says its login, or asks for the tool that Nexus's copy names.
    let works = |e: &StoredEvent| matches!(e.event, WbEvent::Approval { .. } | WbEvent::Text { .. });
    let events = s
        .until(&id, |events| events.iter().skip_while(|e| !lost(e)).any(works))
        .await;
    assert!(quiet(&events), "{events:#?}");
    s.workbench.shutdown().await;
}
