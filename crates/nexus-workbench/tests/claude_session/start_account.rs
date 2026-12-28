//! `createSession` with a `planAccount`: the session runs on that account, or it does not run.

use super::*;
use nexus_protocol::start::{CreateSessionArgs, SessionStart};
use nexus_workbench::ThreadPatch;
use nexus_workbench::api::Api;
use nexus_workbench::start_resolver::{NotStarted, Started};
use serde_json::{Value, json};

struct Bench {
    s: Setup,
    config: Config,
    api: Api,
    /// The two accounts that the person added to Claude Code's own sign-in.
    first: String,
    second: String,
}

fn usage(account: Option<&str>, used_percent: f64) -> PlanUsage {
    PlanUsage {
        email: Some(format!("{}@example.com", account.unwrap_or("own"))),
        plan: Some("Claude Max".into()),
        signed_in: true,
        no_reading: None,
        limits: vec![Limit {
            models: Vec::new(),
            label: "Session".into(),
            used_percent,
            resets_at: None,
        }],
        ..PlanUsage::signed_out(SessionAgent::Claude, account.map(String::from))
    }
}

/// Sessions move near a limit, as they do unless the person turns it off.
fn bench(name: &str) -> Bench {
    let s = setup(name);
    let (accounts, home) = (s.root.join("accounts"), s.root.join("home-claude"));
    std::fs::create_dir_all(&home).expect("a folder");
    // An account's id is the time it was added.
    let add = |id: &str| {
        let folder = accounts.join("claude").join(id);
        std::fs::create_dir_all(&folder).expect("a folder");
        std::fs::write(folder.join(".credentials.json"), "{}").expect("a sign-in");
        std::fs::write(folder.join("settings.json"), "{}").expect("settings");
        id.to_owned()
    };
    let (first, second) = (add("a_1"), add("a_2"));
    let config = Config {
        scope: "gw|org".into(),
        accounts: Some(accounts),
        shell: process::Shell::sh(),
        ..Config::default()
    };
    let api = open(&s, &config);
    Bench {
        s,
        config,
        api,
        first,
        second,
    }
}

fn open(s: &Setup, config: &Config) -> Api {
    let store = Store::open(&s.root.join("accounts.sqlite3")).expect("a store");
    let workbench = Workbench::new(store, s.host.clone(), config.clone()).expect("a workbench");
    workbench.add_project(&s.root.join("repo")).expect("a project");
    crate::api::api_for(workbench, s.root.clone())
}

impl Bench {
    fn plans(&self, plans: Vec<PlanUsage>) {
        self.api.workbench().checked_plans(&plans);
        *self.s.host.plans.lock().expect("plans") = plans;
    }

    #[expect(clippy::result_large_err, reason = "the engine's own refusal, once for each start")]
    async fn start(&self, key: &str, text: &str, asks: Value) -> Result<Started, NotStarted> {
        let projects = self.api.workbench().projects().expect("projects");
        let mut args = json!({ "project": projects[0].id, "text": text, "agent": "claude", "idempotencyKey": key,
            "worktree": false, "model": "default", "effort": "default" });
        for (name, ask) in asks.as_object().expect("fields") {
            args[name] = ask.clone();
        }
        let args: CreateSessionArgs = serde_json::from_value(args).expect("arguments");
        self.api.create_session(args).await
    }

    async fn refused(&self, key: &str, asks: Value) -> String {
        match self.start(key, "hello", asks).await {
            Err(NotStarted::Refused(error)) => {
                assert_eq!(error.param.as_deref(), Some("planAccount"), "{error:?}");
                error.message
            }
            other => panic!("{other:?}"),
        }
    }

    /// The account that each launch ran on. None: Claude Code's own sign-in.
    fn ran_on(&self) -> Vec<Option<String>> {
        let launches = self.s.host.launches.lock().expect("launches");
        let account = |launch: &LaunchRequest| Some(launch.account_dir.as_ref()?.file_name()?.to_str()?.to_owned());
        launches.iter().map(account).collect()
    }

    async fn turns(&self, session: &str, count: usize) -> Vec<TurnStatus> {
        let events = wait_for(self.api.workbench(), session, |e| turn_ends(e).len() >= count).await;
        turn_ends(&events)
    }

    async fn ends(self) {
        self.api.workbench().shutdown().await;
        self.s.workbench.shutdown().await;
        let _ = std::fs::remove_dir_all(&self.s.root);
    }
}

fn account(start: &SessionStart) -> Option<&str> {
    start
        .plan_account
        .as_ref()
        .expect("the engine names it")
        .value
        .as_deref()
}

/// The named account is used up before the first turn, and two others have room. The session starts on it, stays on it
/// after its plan refuses a turn, and after the service starts again. Only the person moves it.
#[tokio::test]
async fn a_session_stays_on_the_account_that_its_start_named() {
    let mut b = bench("named-account");
    let second = b.second.clone();
    b.plans(vec![
        usage(None, 5.0),
        usage(Some(&b.first), 10.0),
        usage(Some(&second), 100.0),
    ]);
    let named = json!({ "planAccount": second });
    let started = b.start("k-1", "hitlimit", named.clone()).await.expect("started");
    let id = started.session.clone();
    assert_eq!(account(&started.start), Some(second.as_str()));
    let provider = started.start.provider.value.as_deref();
    assert_eq!(provider, Some("subscription:claude:own"));
    assert_eq!(b.turns(&id, 1).await, [TurnStatus::Error]);
    let stopped = thread(b.api.workbench(), &id);
    assert!(stopped.limited.is_some(), "it waits for its own account's reset");
    assert_eq!(
        b.api.workbench().active_account(),
        None,
        "new sessions start where they did"
    );

    b.api.workbench().shutdown().await;
    b.api = open(&b.s, &b.config);
    b.plans(vec![
        usage(None, 5.0),
        usage(Some(&b.first), 10.0),
        usage(Some(&second), 100.0),
    ]);
    b.api.workbench().send(&id, "hello again").await.expect("sent");
    b.turns(&id, 2).await;
    assert!(b.ran_on().len() > 1, "the service started the agent again");
    assert!(
        b.ran_on().iter().all(|on| on.as_ref() == Some(&second)),
        "{:?}",
        b.ran_on()
    );
    // The lost answer's retry finds the session. It says the account that the session is on.
    let again = b.start("k-1", "hitlimit", named).await.expect("the same session");
    assert_eq!(
        (again.session, account(&again.start)),
        (id.clone(), Some(second.as_str()))
    );

    let own = ThreadPatch {
        account: Some(None),
        ..ThreadPatch::default()
    };
    b.api.workbench().update(&id, own).expect("the person moves it");
    b.api.workbench().send(&id, "and here").await.expect("sent");
    b.turns(&id, 3).await;
    assert_eq!(b.ran_on().last(), Some(&None));
    b.ends().await;
}

/// Two sessions without a parent run on one account, and it gets near its limit. The one whose start named no account
/// moves to the account with the most left. The one whose start named it stays.
#[tokio::test]
async fn near_a_limit_only_a_session_that_named_no_account_moves() {
    let b = bench("named-or-not");
    let plans = |own: f64| {
        vec![
            usage(None, own),
            usage(Some(&b.first), 10.0),
            usage(Some(&b.second), 50.0),
        ]
    };
    b.plans(plans(5.0));
    let unnamed = json!({ "provider": "subscription:claude:own" });
    let free = b.start("k-1", "hello", unnamed).await.expect("started").session;
    let named = json!({ "planAccount": "" });
    let stays = b.start("k-2", "hello", named).await.expect("started").session;
    for id in [&free, &stays] {
        b.turns(id, 1).await;
        assert_eq!(thread(b.api.workbench(), id).account, None);
    }

    b.plans(plans(95.0));
    for id in [&stays, &free] {
        b.api.workbench().send(id, "hello again").await.expect("sent");
        assert_eq!(b.turns(id, 2).await, [TurnStatus::Completed; 2]);
    }
    assert_eq!(thread(b.api.workbench(), &stays).account, None);
    assert_eq!(thread(b.api.workbench(), &free).account, Some(b.first.clone()));
    assert_eq!(b.ran_on().last(), Some(&Some(b.first.clone())), "its agent moved too");
    b.ends().await;
}

#[tokio::test]
async fn a_named_account_that_is_gone_starts_no_agent_on_another() {
    let b = bench("named-account-gone");
    b.plans(vec![
        usage(None, 5.0),
        usage(Some(&b.first), 10.0),
        usage(Some(&b.second), 10.0),
    ]);
    let started = b.start("k-1", "hello", json!({ "planAccount": b.first })).await;
    let id = started.expect("started").session;
    assert_eq!(b.turns(&id, 1).await, [TurnStatus::Completed]);
    let ran = b.ran_on().len();
    b.api.workbench().shutdown().await;
    std::fs::remove_dir_all(b.s.root.join("accounts/claude").join(&b.first)).expect("removed");
    let bench = Bench {
        api: open(&b.s, &b.config),
        ..b
    };
    let _ = bench.api.workbench().send(&id, "hello again").await;
    assert_eq!(bench.turns(&id, 2).await, [TurnStatus::Completed, TurnStatus::Error]);
    assert_eq!(bench.ran_on().len(), ran, "no other account took the turn");
    bench.ends().await;
}

/// With "Switch accounts near a limit" off, a session whose account is gone says so. It takes no other account.
#[tokio::test]
async fn with_switching_off_a_session_whose_account_is_gone_does_not_move() {
    let b = bench("switching-off-gone");
    b.plans(vec![usage(None, 5.0), usage(Some(&b.first), 10.0)]);
    b.api.workbench().set_rotation(false);
    b.api.workbench().use_account(Some(b.first.clone()));
    let plan = json!({ "provider": "subscription:claude:own" });
    let id = b.start("k-1", "hello", plan).await.expect("started").session;
    b.turns(&id, 1).await;
    b.api.workbench().stop(&id).expect("stopped");
    until_stopped(b.api.workbench(), &id).await;
    std::fs::remove_dir_all(b.s.root.join("accounts/claude").join(&b.first)).expect("removed");
    let _ = b.api.workbench().send(&id, "hello again").await;
    assert_eq!(b.turns(&id, 2).await, [TurnStatus::Completed, TurnStatus::Error]);
    assert_eq!(b.ran_on(), [Some(b.first.clone())], "no other account took the turn");
    b.ends().await;
}

#[tokio::test]
async fn a_start_on_an_account_that_cannot_pay_makes_no_session() {
    let b = bench("named-account-refused");
    let gone = PlanUsage {
        no_reading: Some(nexus_workbench::plans::NoReading::SignedOut),
        ..PlanUsage::signed_out(SessionAgent::Claude, Some(b.second.clone()))
    };
    b.plans(vec![usage(None, 5.0), usage(Some(&b.first), 10.0), gone]);
    let out = b.refused("k-1", json!({ "planAccount": b.second })).await;
    assert!(out.contains("signed out"), "{out}");
    for (key, asks) in [
        ("k-2", json!({ "planAccount": "a_9" })),
        ("k-3", json!({ "planAccount": "../claude/a_1" })),
        ("k-4", json!({ "planAccount": b.first, "provider": "nexus" })),
        ("k-5", json!({ "planAccount": b.first, "agent": null })),
    ] {
        b.refused(key, asks).await;
    }
    assert!(b.api.workbench().threads().expect("sessions").is_empty());

    // One key makes one session, on one account.
    let started = b.start("k-6", "hello", json!({ "planAccount": b.first })).await;
    let id = started.expect("started").session;
    b.turns(&id, 1).await;
    b.refused("k-6", json!({ "planAccount": "" })).await;
    b.refused("k-6", json!({ "provider": "subscription:claude:own" })).await;
    assert_eq!(b.ran_on(), [Some(b.first.clone())]);
    b.ends().await;
}

/// A limit can still move a session whose start names no account, so the answer names one only when that is settled.
#[tokio::test]
async fn a_start_that_names_no_account_never_answers_a_wrong_one() {
    let b = bench("unnamed-account");
    b.plans(vec![
        usage(None, 95.0),
        usage(Some(&b.first), 10.0),
        usage(Some(&b.second), 50.0),
    ]);
    let plan = json!({ "provider": "subscription:claude:own" });
    let started = b.start("k-1", "hello", plan).await.expect("started");
    b.turns(&started.session, 1).await;
    assert_eq!(b.ran_on(), [Some(b.first.clone())]);
    let said = account(&started.start);
    assert!(said.is_none() || said == Some(b.first.as_str()), "{said:?}");
    let nexus = b.start("k-2", "hello", json!({ "provider": "nexus" })).await;
    assert_eq!(account(&nexus.expect("started").start), None);
    b.ends().await;
}

/// Loses Claude Code's own copy of the session's conversation, with its agent stopped.
async fn lose_the_conversation(b: &Bench, session: &str) {
    b.api.workbench().stop(session).expect("stopped");
    until_stopped(b.api.workbench(), session).await;
    let first = b.s.host.launches.lock().expect("launches")[0].clone();
    let native = launch_arg(&first, "--session-id").expect("a conversation");
    std::fs::remove_file(b.s.host.memory.join(native)).expect("the conversation");
}

/// Waits for the start number `count`, and answers the account that it ran on.
async fn start_number(b: &Bench, count: usize) -> Option<String> {
    for _ in 0..400 {
        if let Some(on) = b.ran_on().get(count - 1) {
            return on.clone();
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no start number {count}");
}

/// Claude Code cannot open the conversation, so the session starts a new one. The account that the person picked for
/// the session pays for that one too, and not the account for new sessions.
#[tokio::test]
async fn a_conversation_that_starts_again_stays_on_the_picked_account() {
    let b = bench("reopened-account");
    b.plans(vec![
        usage(None, 5.0),
        usage(Some(&b.first), 10.0),
        usage(Some(&b.second), 10.0),
    ]);
    b.api.workbench().use_account(Some(b.first.clone()));
    let plan = json!({ "provider": "subscription:claude:own" });
    let id = b.start("k-1", "hello", plan).await.expect("started").session;
    b.turns(&id, 1).await;
    assert_eq!(
        b.ran_on(),
        [Some(b.first.clone())],
        "a new session takes the account for new ones"
    );
    let pick = ThreadPatch {
        account: Some(Some(b.second.clone())),
        ..ThreadPatch::default()
    };
    b.api.workbench().update(&id, pick).expect("the pick");
    b.api.workbench().send(&id, "hello again").await.expect("sent");
    b.turns(&id, 2).await;
    assert_eq!(start_number(&b, 2).await, Some(b.second.clone()));

    lose_the_conversation(&b, &id).await;
    b.api.workbench().send(&id, "go on").await.expect("sent");
    assert_eq!(
        start_number(&b, 3).await,
        Some(b.second.clone()),
        "the start that cannot open it"
    );
    assert_eq!(
        start_number(&b, 4).await,
        Some(b.second.clone()),
        "the new conversation"
    );
    assert_eq!(thread(b.api.workbench(), &id).account, Some(b.second.clone()));
    assert_eq!(b.api.workbench().active_account(), Some(b.first.clone()));
    b.ends().await;
}

/// A rewind to before the first message starts the conversation again, on the account that the session had.
#[tokio::test]
async fn a_session_rewound_to_its_start_keeps_its_account() {
    let b = bench("rewound-account");
    b.plans(vec![usage(None, 5.0), usage(Some(&b.first), 10.0)]);
    let plan = json!({ "provider": "subscription:claude:own" });
    let id = b.start("k-1", "hello", plan).await.expect("started").session;
    b.turns(&id, 1).await;
    b.api.workbench().use_account(Some(b.first.clone()));
    let events = b.api.workbench().events(&id, 0).expect("events");
    let message = events
        .iter()
        .find(|e| matches!(e.event, WbEvent::User { .. }))
        .expect("the message");
    until_idle(b.api.workbench(), &id).await;
    b.api
        .workbench()
        .rewind_message(&id, message.seq)
        .await
        .expect("rewound");
    b.api.workbench().send(&id, "hello instead").await.expect("sent");
    assert_eq!(start_number(&b, 2).await, None);
    b.ends().await;
}
