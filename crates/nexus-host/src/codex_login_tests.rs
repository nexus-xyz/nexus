use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::io::{DuplexStream, Lines, duplex};

use super::*;

/// Nexus's answers, in order, and the version each request named.
#[derive(Clone, Default)]
struct Fake {
    answers: Arc<Mutex<VecDeque<Result<PlanLogin, String>>>>,
    refused: Arc<Mutex<Vec<Option<String>>>>,
    /// Nexus gives no answer at all.
    silent: Arc<AtomicBool>,
}

impl Fake {
    fn new(answers: impl IntoIterator<Item = Result<PlanLogin, String>>) -> Fake {
        let fake = Fake::default();
        fake.answers.lock().expect("answers").extend(answers);
        fake
    }
}

impl Source for Fake {
    fn login(&self, refused: Option<String>) -> BoxFuture<'static, Result<PlanLogin, String>> {
        self.refused.lock().expect("refused").push(refused);
        if self.silent.load(Ordering::Relaxed) {
            return std::future::pending().boxed();
        }
        let answer = self.answers.lock().expect("answers").pop_front();
        async move { answer.unwrap_or_else(|| Err("asked too often".into())) }.boxed()
    }
}

fn login(token: &str, version: &str) -> PlanLogin {
    serde_json::from_value(json!({
        "maker": "chatgpt", "token": token, "version": version, "accountId": "acct_1", "plan": "plus",
    }))
    .expect("a login")
}

/// One end of a pair of pipes: lines out, lines in.
struct Side {
    write: DuplexStream,
    read: Lines<BufReader<DuplexStream>>,
}

impl Side {
    async fn say(&mut self, message: Value) {
        self.write.write_all(&line_of(&message)).await.expect("write");
    }

    async fn hear(&mut self) -> Value {
        let line = tokio::time::timeout(Duration::from_secs(10), self.read.next_line())
            .await
            .expect("no line came")
            .expect("read")
            .expect("closed");
        serde_json::from_str(&line).expect("JSON")
    }

    async fn hears_nothing(&mut self) {
        let line = tokio::time::timeout(Duration::from_millis(100), self.read.next_line()).await;
        assert!(line.is_err(), "{line:?}");
    }
}

type Carried = tokio::task::JoinHandle<Result<(), String>>;

/// The workbench's side, Codex's side, and the process between them.
fn between(source: Fake) -> (Side, Side, Carried) {
    let ((app_in, from_app), (to_app, app_out)) = (duplex(1 << 16), duplex(1 << 16));
    let ((codex_in, from_codex), (to_codex, codex_out)) = (duplex(1 << 16), duplex(1 << 16));
    let side = |write, read| Side {
        write,
        read: BufReader::new(read).lines(),
    };
    let ends = Ends {
        from_app: BufReader::new(from_app),
        to_app,
        from_codex: BufReader::new(from_codex),
        to_codex: Some(to_codex),
        given: HistorySecrets::default(),
    };
    let carried = nexus_task::spawn(async move { ends.carry(&source).await });
    (side(app_in, app_out), side(codex_in, codex_out), carried)
}

/// Starts a session up to Codex's answer to the sign-in.
async fn signed_in(app: &mut Side, codex: &mut Side) {
    app.say(json!({"id": 1, "method": "initialize"})).await;
    assert_eq!(codex.hear().await["method"], "initialize");
    app.say(json!({"method": "initialized"})).await;
    assert_eq!(codex.hear().await["method"], "initialized");
    assert_eq!(codex.hear().await["id"], LOGIN_ID);
    codex
        .say(json!({"id": LOGIN_ID, "result": {"type": "chatgptAuthTokens"}}))
        .await;
}

/// The workbench sends `thread/start` in the same breath as `initialized`: Codex must be signed in before it reads it.
#[tokio::test]
async fn codex_is_signed_in_before_its_first_thread() {
    let (mut app, mut codex, _carried) = between(Fake::new([Ok(login("fixture-1", "v1"))]));
    app.say(json!({"id": 1, "method": "initialize"})).await;
    app.say(json!({"method": "initialized"})).await;
    app.say(json!({"id": 2, "method": "thread/start"})).await;
    assert_eq!(codex.hear().await["id"], 1);
    assert_eq!(codex.hear().await["method"], "initialized");
    let asked = codex.hear().await;
    assert_eq!(asked["method"], "account/login/start");
    assert_eq!(
        asked["params"],
        json!({
            "type": "chatgptAuthTokens", "accessToken": "fixture-1", "chatgptAccountId": "acct_1",
            "chatgptPlanType": "plus",
        })
    );
    codex.hears_nothing().await;

    codex.say(json!({"id": 1, "result": {}})).await;
    codex.say(json!({"id": LOGIN_ID, "result": {}})).await;
    assert_eq!(codex.hear().await["id"], 2);
    // The workbench gets its own answer, and never the sign-in's.
    assert_eq!(app.hear().await["id"], 1);
    app.hears_nothing().await;
}

/// Codex asks for a new token: it comes from Nexus, which hears the version that was refused, and turns go on.
#[tokio::test]
async fn a_refresh_is_answered_by_nexus_and_hidden_from_the_workbench() {
    let nexus = Fake::new([
        Ok(login("fixture-1", "v1")),
        Ok(login("fixture-2", "v2")),
        Err("ended".into()),
    ]);
    let (mut app, mut codex, _carried) = between(nexus.clone());
    signed_in(&mut app, &mut codex).await;
    codex
        .say(json!({"id": 7, "method": REFRESH, "params": {"reason": "unauthorized"}}))
        .await;
    let answer = codex.hear().await;
    assert_eq!(
        (&answer["id"], &answer["result"]["accessToken"]),
        (&json!(7), &json!("fixture-2"))
    );

    // Nexus says no: Codex hears why, and gets no token.
    codex.say(json!({"id": 8, "method": REFRESH})).await;
    let answer = codex.hear().await;
    assert_eq!(
        (&answer["id"], &answer["error"]["message"]),
        (&json!(8), &json!("ended"))
    );
    app.hears_nothing().await;
    let refused = nexus.refused.lock().expect("refused").clone();
    assert_eq!(refused, [None, Some("v1".into()), Some("v2".into())]);
}

/// Nexus is slow: Codex hears a no before it gives up by itself (10 seconds). Codex still holds the first token, so its
/// next request names that one again.
#[tokio::test(start_paused = true)]
async fn a_slow_renewal_is_answered_before_codex_gives_up() {
    let nexus = Fake::new([Ok(login("fixture-1", "v1"))]);
    let (mut app, mut codex, _carried) = between(nexus.clone());
    signed_in(&mut app, &mut codex).await;
    nexus.silent.store(true, Ordering::Relaxed);
    let asked = tokio::time::Instant::now();
    codex.say(json!({"id": 7, "method": REFRESH})).await;
    let answer = codex.hear().await;
    assert_eq!(answer["error"]["message"], NOT_RENEWED);
    assert!(asked.elapsed() < Duration::from_secs(10), "{:?}", asked.elapsed());

    nexus.silent.store(false, Ordering::Relaxed);
    nexus
        .answers
        .lock()
        .expect("answers")
        .push_back(Ok(login("fixture-2", "v2")));
    codex.say(json!({"id": 8, "method": REFRESH})).await;
    assert_eq!(codex.hear().await["result"]["accessToken"], "fixture-2");
    let refused = nexus.refused.lock().expect("refused").clone();
    assert_eq!(refused, [None, Some("v1".into()), Some("v1".into())]);
}

/// An agent prints the first token and a renewed one: neither reaches the workbench, so neither is in the history.
#[tokio::test]
async fn a_printed_token_is_taken_out_a_renewed_one_too() {
    let nexus = Fake::new([Ok(login("fixture-1", "v1")), Ok(login("fixture-2", "v2"))]);
    let (mut app, mut codex, _carried) = between(nexus);
    signed_in(&mut app, &mut codex).await;
    codex.say(json!({"id": 7, "method": REFRESH})).await;
    codex.hear().await;
    codex
        .say(json!({"method": "item/completed", "params": {"output": "a fixture-1 b fixture-2 c"}}))
        .await;
    assert_eq!(app.hear().await["params"]["output"], "a [redacted] b [redacted] c");
}

/// A model that writes the protocol's own words is not the protocol: the line reaches the workbench as it is.
#[tokio::test]
async fn text_that_names_the_requests_passes_unchanged() {
    let (mut app, mut codex, _carried) = between(Fake::new([Ok(login("fixture-1", "v1"))]));
    signed_in(&mut app, &mut codex).await;
    let said = json!({"method": "item/agentMessage/delta", "params": {"delta": format!("{REFRESH} {LOGIN_ID}")}});
    codex.say(said.clone()).await;
    assert_eq!(app.hear().await, said);
}

/// Codex refuses the login: the process ends, and its error repeats nothing of what Codex said.
#[tokio::test]
async fn a_login_codex_refuses_ends_the_run_without_its_words() {
    let (mut app, mut codex, carried) = between(Fake::new([Ok(login("fixture-1", "v1"))]));
    app.say(json!({"method": "initialized"})).await;
    codex.hear().await;
    codex.hear().await;
    codex
        .say(json!({"id": LOGIN_ID, "error": {"code": -32600, "message": "bad token fixture-1"}}))
        .await;
    let why = carried.await.expect("task").expect_err("went on");
    assert!(why.contains("-32600") && !why.contains("fixture-1"), "{why}");
}

/// The workbench closes its end: Codex sees its input close, and the last lines still arrive.
#[tokio::test]
async fn a_closed_workbench_ends_codex_after_its_last_line() {
    let (mut app, mut codex, carried) = between(Fake::new([Ok(login("fixture-1", "v1"))]));
    signed_in(&mut app, &mut codex).await;
    let Side { write, mut read } = app;
    drop(write);
    assert_eq!(codex.read.next_line().await.expect("read"), None);
    codex.say(json!({"method": "last"})).await;
    drop(codex);
    assert!(read.next_line().await.expect("read").expect("a line").contains("last"));
    assert_eq!(carried.await.expect("task"), Ok(()));
}

/// The person picked another account while a turn runs. Codex asks for a new token: it gets none of the other account in
/// this turn. The next turn begins once Codex is signed in to that account.
#[tokio::test]
async fn another_account_never_enters_a_turn_and_begins_the_next_one() {
    let other = |change: (&str, &str)| {
        let mut login = json!({
            "maker": "chatgpt", "loginId": "pln_1", "token": "fixture-2", "version": "v2",
            "account": "mark-1", "accountId": "acct_1",
        });
        login[change.0] = json!(change.1);
        serde_json::from_value::<PlanLogin>(login).expect("a login")
    };
    let mut first = login("fixture-1", "v1");
    first.login_id = Some("pln_1".into());
    // An older Nexus names no account: that alone is no other one.
    let unnamed = first.clone();
    first.account = Some("mark-1".into());
    assert!(unnamed.is_same_login(&first) && first.is_same_login(&unnamed));
    // Another workspace, and another person's account in a workspace of the same id. The last: the same login, connected again
    // as another account.
    for change in [("accountId", "acct_2"), ("loginId", "pln_2"), ("account", "mark-2")] {
        let nexus = Fake::new([Ok(first.clone()), Ok(other(change)), Ok(other(change))]);
        let (mut app, mut codex, _carried) = between(nexus.clone());
        signed_in(&mut app, &mut codex).await;
        app.say(json!({"id": 2, "method": "turn/start"})).await;
        assert_eq!(codex.hear().await["id"], 2);
        codex.say(json!({"id": 7, "method": REFRESH})).await;
        let answer = codex.hear().await;
        assert_eq!(answer["error"]["message"], OTHER_ACCOUNT, "{change:?}");
        assert!(answer.get("result").is_none(), "{change:?}");

        // What is not a new turn passes as before.
        app.say(json!({"id": 3, "method": "turn/interrupt"})).await;
        assert_eq!(codex.hear().await["id"], 3);
        app.say(json!({"id": 4, "method": "turn/start"})).await;
        let asked = codex.hear().await;
        assert_eq!(
            (&asked["method"], &asked["params"]["accessToken"]),
            (&json!("account/login/start"), &json!("fixture-2")),
            "{change:?}"
        );
        codex.hears_nothing().await;
        codex.say(json!({"id": LOGIN_ID, "result": {}})).await;
        assert_eq!(codex.hear().await["id"], 4, "{change:?}");
        app.hears_nothing().await;
        let refused = nexus.refused.lock().expect("refused").clone();
        assert_eq!(refused, [None, Some("v1".into()), None]);
    }
}

/// What Codex writes to its error output passes on, without a token this process was given.
#[tokio::test]
async fn the_error_output_holds_no_token() {
    let given = HistorySecrets::default();
    given.remember(["fixture-token"]);
    let said = &b"bad fixture-token\nodd \xff fixture-token\nno newline"[..];
    let mut heard = Vec::new();
    errors_without(given, BufReader::new(said), &mut heard).await;
    assert_eq!(
        String::from_utf8_lossy(&heard),
        "bad [redacted]\nodd \u{fffd} [redacted]\nno newline"
    );
}
