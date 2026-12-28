//! A plan launch on a cloud machine whose session runs on its person's plan login: ChatGPT's from Nexus, and Claude's
//! from the person's own app. The Gateway, the app and the agent are fakes, and each token is a fixture.

use std::sync::Mutex;

use nexus_credentials::plan_sign_in::ANTHROPIC_TOKEN_ENV as TOKEN;
use serde_json::{Value, json};

use super::plan_sign_in_tests::{gateway_with, machine_on, request};
use super::*;

const PATH: &str = "/v1/cloud/machines/bx_1/plan-login";
const SOON: Duration = Duration::from_secs(20);

/// What the fake Gateway was asked at [`PATH`]: each whole request.
type Asked = Arc<Mutex<Vec<String>>>;

/// A cloud machine whose Gateway answers [`PATH`] with `status` and `body`.
async fn machine(status: u16, body: Value) -> (tempfile::TempDir, Arc<HeadlessHost>, String, Asked) {
    let asked = Asked::default();
    let seen = asked.clone();
    let gateway = gateway_with(move |path, head| {
        (path == PATH).then(|| {
            seen.lock().expect("asked").push(head.to_string());
            (status, body.clone())
        })
    })
    .await;
    let (dir, host, gateway) = machine_on(gateway, Duration::from_millis(300));
    on_login(dir.path(), true);
    (dir, host, gateway, asked)
}

/// Writes in `cloud.json` whether Nexus made this machine for a session on a stored login.
fn on_login(dir: &Path, yes: bool) {
    let path = dir.join("cloud.json");
    let mut cloud: Value = serde_json::from_slice(&std::fs::read(&path).expect("cloud.json")).expect("JSON");
    cloud
        .as_object_mut()
        .expect("an object")
        .retain(|name, _| name != "planLogin");
    if yes {
        cloud["planLogin"] = json!(true);
        cloud["planLoginSession"] = json!("cs_1");
    }
    std::fs::write(&path, cloud.to_string()).expect("cloud.json");
}

fn login() -> Value {
    json!({ "maker": "chatgpt", "token": "fixture-plan", "version": "v1", "accountId": "acct_1" })
}

fn codex(gateway: &str, dir: &Path) -> LaunchRequest {
    LaunchRequest {
        agent: SessionAgent::Codex,
        ..request(gateway, dir, Via::Subscription)
    }
}

/// What Nexus says of a session on the plan that the person's own device keeps.
fn on_device() -> Value {
    json!({ "maker": "claude", "onDevice": true, "sessionId": "cs_1" })
}

const CLAUDE: &str = "sk-ant-oat01-fixture-plan-fixture-plan";

/// The person's app gives their Claude login, sealed to the machine's key.
fn app_gives(host: &HeadlessHost) {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
    let asked = host.plan_key().expect("a key");
    let key = B64.decode(asked["key"].as_str().expect("key")).expect("base64url");
    let machine = asked["machine"].as_str().expect("machine");
    let sealed = nexus_client::e2e::seal_plan_login(machine, &key.try_into().expect("32 bytes"), CLAUDE.as_bytes())
        .expect("sealed");
    host.take_plan_login(&json!({ "sealed": B64.encode(sealed) }))
        .expect("taken");
}

/// Claude starts on what the person's app gave, while the start waits for it. Nexus is asked only whether it may, and
/// nothing writes the token down.
#[tokio::test]
async fn claude_starts_on_the_login_the_persons_app_gives() {
    let (dir, mut host, gateway, asked) = machine(200, on_device()).await;
    Arc::get_mut(&mut host).expect("one host").plan_sign_in_wait = SOON;
    let start = host.launch(request(&gateway, dir.path(), Via::Subscription));
    let (launch, ()) = tokio::join!(start, async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        app_gives(&host);
    });
    let launch = launch.expect("launched");
    assert_eq!(launch.spawn.env.get(TOKEN).map(String::as_str), Some(CLAUDE));
    assert!(launch.spawn.args.iter().all(|arg| !arg.contains("fixture-plan")));
    assert!(!format!("{launch:?}").contains("fixture-plan"));
    assert_eq!(asked.lock().expect("asked").len(), 1);
    assert!(!asked.lock().expect("asked")[0].contains("fixture-plan"));
    for file in files_in(dir.path()) {
        let text = std::fs::read(&file).unwrap_or_default();
        assert!(
            !text.windows(12).any(|part| part == b"fixture-plan"),
            "{} holds the token",
            file.display()
        );
    }

    // Anthropic refuses it: the session says what to do, and the next start waits for an app again.
    assert_eq!(host.plan_login_refused("t", "API Error: 500"), None);
    assert_eq!(host.plan_key().expect("a key")["wanted"], false);
    let said = host
        .plan_login_refused("t", "OAuth token has expired · Please run /login")
        .expect("the session says it");
    assert!(said.contains("Connect it again"), "{said}");
    assert_eq!(host.plan_key().expect("a key")["wanted"], true);
}

/// None of the person's apps is open: the start stops and says so. No sign-in on the machine takes its place.
#[tokio::test]
async fn claude_without_an_open_app_stops_and_takes_no_other_login() {
    let (dir, host, gateway, _) = machine(200, on_device()).await;
    assert!(host.takes_plan_login());
    nexus_client::config::write_private(
        &dir.path().join("agent.env"),
        format!("{TOKEN}=fixture-other\n").as_bytes(),
    )
    .expect("agent.env");
    let Err(refused) = host.launch(request(&gateway, dir.path(), Via::Subscription)).await else {
        panic!("started on another login");
    };
    assert!(refused.contains(crate::plan_from_app::NO_APP), "{refused}");
}

/// Nexus is asked at each start, also when the host has the login: a stopped session, a switch that is off, another
/// session's answer and no answer each stop Claude at once, without a wait for an app.
#[tokio::test]
async fn claude_starts_only_while_nexus_says_it_may() {
    let stopped = json!({ "error": { "message": "You stopped your sessions", "code": "plan_login_session_stopped" } });
    let mut other = on_device();
    other["sessionId"] = json!("cs_2");
    for (status, body, why) in [
        (409, stopped, "You stopped your sessions"),
        (
            404,
            json!({ "error": { "message": "none", "code": "no_plan_login" } }),
            "Start a new session",
        ),
        (200, login(), "Start a new session"),
        (200, other, "another session"),
        (502, json!({}), crate::plan_login::UNREACHABLE),
    ] {
        let (dir, mut host, gateway, _) = machine(status, body).await;
        // Nothing here waits for an app: that would run into the test's own limit.
        Arc::get_mut(&mut host).expect("one host").plan_sign_in_wait = Duration::from_secs(600);
        app_gives(&host);
        let start = host.launch(request(&gateway, dir.path(), Via::Subscription));
        let Err(refused) = tokio::time::timeout(SOON, start).await.expect("it waited") else {
            panic!("started although Nexus said {status}");
        };
        assert!(refused.contains(why), "{refused}");
        assert!(!refused.contains("fixture-plan"), "{refused}");
    }
}

/// After a disconnect the host has the login no more, nor what it takes out of its history. An app gives it again.
#[tokio::test]
async fn a_login_that_is_gone_leaves_the_host() {
    let (dir, host, gateway, _) = machine(200, on_device()).await;
    app_gives(&host);
    host.launch(request(&gateway, dir.path(), Via::Subscription))
        .await
        .expect("launched");
    host.plan_login_gone();
    assert_eq!(host.plan_key().expect("a key")["wanted"], true);
    let Err(refused) = host.launch(request(&gateway, dir.path(), Via::Subscription)).await else {
        panic!("started on a login that is gone");
    };
    assert!(refused.contains(crate::plan_from_app::NO_APP), "{refused}");
}

/// The history keeps no login that an agent printed, also when the host starts again before it sends the history.
#[tokio::test]
async fn the_history_keeps_no_login_after_a_restart() {
    use nexus_workbench::event::WbEvent;
    use nexus_workbench::store::Store;

    let chatgpt = {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
        let claims = B64.encode(r#"{"iss":"https://auth.openai.com","sub":"fixture"}"#);
        format!("{}.{claims}.{}", B64.encode(r#"{"alg":"RS256"}"#), "c2ln".repeat(10))
    };
    for token in [CLAUDE, chatgpt.as_str()] {
        let (dir, _, _, _) = machine(200, on_device()).await;
        let path = dir.path().join("store.sqlite3");
        // The run before writes its rows through the host's cleaner.
        {
            let host = after_a_restart(dir.path());
            let store = Store::open(&path).expect("a store");
            let store = store.cleaned_by(host.row_cleaner());
            let said = json!({ "kind": "text", "id": "m1", "text": format!("TOKEN={token}\nand more") });
            let said: WbEvent = serde_json::from_value(said).expect("an event");
            let kept = store.append("t", 1, &said).expect("a row");
            assert!(!serde_json::to_string(&kept.event).expect("JSON").contains(token));
        }
        for file in files_in(dir.path()) {
            let bytes = std::fs::read(&file).unwrap_or_default();
            assert!(
                !bytes.windows(token.len()).any(|part| part == token.as_bytes()),
                "{}",
                file.display()
            );
        }

        // A row that did not pass the cleaner is cleaned when it is sent.
        let host = after_a_restart(dir.path());
        let raw = json!({ "kind": "notice", "text": format!("TOKEN={token}") }).to_string();
        let sent = host
            .history_secrets()
            .expect("a server")
            .snapshot()
            .body(&raw)
            .expect("text")
            .into_owned();
        assert_eq!(
            sent,
            json!({ "kind": "notice", "text": "TOKEN=[redacted]" }).to_string()
        );
    }
}

/// A host on the folder `dir`, which knows nothing of the run before.
fn after_a_restart(dir: &Path) -> HeadlessHost {
    HeadlessHost::new(
        None,
        dir.to_path_buf(),
        Hub::new(),
        Shell::sh(),
        true,
        LocalProvidersOptIn::Disabled,
    )
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).expect("a folder").flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => found.extend(files_in(&entry.path())),
            Ok(kind) if kind.is_file() => found.push(entry.path()),
            _ => {}
        }
    }
    found
}

/// Nexus gives no answer: the host asks again for a while, then the start stops in plain words. The next one that works starts.
#[tokio::test]
async fn no_answer_from_nexus_stops_the_start_in_plain_words() {
    let body = json!({ "error": { "message": "upstream connect error", "code": "bad_gateway" } });
    let (dir, host, gateway, asked) = machine(502, body).await;
    let Err(refused) = host.launch(codex(&gateway, dir.path())).await else {
        panic!("started without an answer");
    };
    assert!(refused.contains(crate::plan_login::UNREACHABLE), "{refused}");
    assert!(!refused.contains("upstream"), "{refused}");
    assert!(asked.lock().expect("asked").len() >= 2, "it asked again");
}

/// Nexus restarts while a start asks: the start goes on once Nexus answers, for ChatGPT and for Claude.
#[tokio::test]
async fn a_short_restart_of_nexus_fails_no_start() {
    let tries = Arc::new(Mutex::new(0));
    let seen = tries.clone();
    let gateway = gateway_with(move |path, _| {
        (path == PATH).then(|| {
            let mut tries = seen.lock().expect("tries");
            *tries += 1;
            // Each of the two asks below meets two failures first.
            match *tries {
                3 => (200, login()),
                6 => (200, on_device()),
                _ => (503, json!({})),
            }
        })
    })
    .await;
    let (dir, _host, _gateway) = machine_on(gateway, Duration::from_millis(300));
    on_login(dir.path(), true);
    let source = crate::plan_login::FromNexus::in_dir(dir.path());
    let found = source.fetch(SessionAgent::Codex, None).await.expect("an answer");
    assert_eq!(found.expect("a login").version, "v1");
    assert_eq!(source.allows_claude().await, Ok(()));
    assert_eq!(*tries.lock().expect("tries"), 6);
}

/// Codex starts behind `codex-login`, which asks for the token itself: the launch holds none.
#[tokio::test]
async fn a_named_login_puts_codex_behind_its_sign_in() {
    let (dir, host, gateway, _) = machine(200, login()).await;
    let launch = tokio::time::timeout(SOON, host.launch(codex(&gateway, dir.path())))
        .await
        .expect("waited for a sign-in")
        .expect("launched");
    let own = [
        "codex-login".to_string(),
        dir.path().to_string_lossy().into_owned(),
        dir.path().join("claude").to_string_lossy().into_owned(),
    ];
    assert_eq!(launch.spawn.args[..3], own);
    assert!(host.signs_in(&launch.spawn));
    let given = launch.spawn.args.iter().chain(launch.spawn.env.values());
    assert!(given.into_iter().all(|text| !text.contains("fixture-plan")));
    assert!(!launch.spawn.env.contains_key(TOKEN));
}

/// A login of the other maker is not this agent's: Codex signs in on the machine, as before, and never holds it.
#[tokio::test]
async fn codex_does_not_get_a_claude_login() {
    let claude = json!({ "maker": "claude", "token": "fixture-plan", "version": "v1" });
    let (dir, mut host, gateway, _) = machine(200, claude).await;
    Arc::get_mut(&mut host).expect("one host").device_sign_in_wait = Duration::from_millis(300);
    let Err(refused) = host.launch(codex(&gateway, dir.path())).await else {
        panic!("started on another maker's login");
    };
    assert!(refused.contains("not signed in"), "{refused}");
}

/// A run that Nexus pays and an extra account never ask, so none of them can hold the login.
#[tokio::test]
async fn only_the_persons_own_plan_asks() {
    let (dir, host, gateway, asked) = machine(200, login()).await;
    let nexus_pays = host
        .launch(request(&gateway, dir.path(), Via::Nexus))
        .await
        .expect("launched");
    assert!(
        nexus_pays
            .spawn
            .env
            .values()
            .all(|value| !value.contains("fixture-plan"))
    );
    let account = LaunchRequest {
        account_dir: Some(dir.path().join("account")),
        ..request(&gateway, dir.path(), Via::Subscription)
    };
    host.launch(account).await.expect("launched");
    assert!(asked.lock().expect("asked").is_empty());
}

/// While plan logins are off Nexus marks no machine. The host then asks for no login and keeps none, even from a Nexus
/// that would give one, and starts or refuses on the machine's own sign-in as it always did.
#[tokio::test]
async fn an_unmarked_machine_asks_for_no_login_and_keeps_none() {
    for agent in [SessionAgent::Claude, SessionAgent::Codex] {
        let (dir, mut host, gateway, asked) = machine(200, login()).await;
        Arc::get_mut(&mut host).expect("one host").device_sign_in_wait = Duration::from_millis(300);
        on_login(dir.path(), false);
        let launch = LaunchRequest {
            agent,
            ..request(&gateway, dir.path(), Via::Subscription)
        };
        let Err(refused) = host.launch(launch).await else {
            panic!("started signed out");
        };
        assert!(!refused.contains(crate::plan_login::UNREACHABLE), "{refused}");
        assert!(!host.plan_logins.has(agent));
        assert!(!host.takes_plan_login(), "a changed login counts for nothing here");
        assert!(host.plan_key().is_err(), "it has no key for an app");
        assert!(host.take_plan_login(&json!({ "sealed": "AAAA" })).is_err());
        assert_eq!(host.plan_login_refused("t", "Not logged in · Please run /login"), None);
        assert!(asked.lock().expect("asked").is_empty());
    }

    let (dir, host, gateway, asked) = machine(200, login()).await;
    on_login(dir.path(), false);
    nexus_client::config::write_private(
        &dir.path().join("agent.env"),
        format!("{TOKEN}=fixture-own\n").as_bytes(),
    )
    .expect("agent.env");
    let launch = host
        .launch(request(&gateway, dir.path(), Via::Subscription))
        .await
        .expect("launched");
    assert_eq!(launch.spawn.env.get(TOKEN).map(String::as_str), Some("fixture-own"));
    assert!(asked.lock().expect("asked").is_empty());
}

/// A person's own server, which they paired, is no machine of Nexus: it asks for no login, whatever `cloud.json` says.
#[tokio::test]
async fn a_paired_server_asks_for_no_login() {
    let (dir, _host, _gateway, asked) = machine(200, login()).await;
    on_login(dir.path(), true);
    std::fs::write(dir.path().join(crate::files::PAIRED), "").expect("paired");
    let source = crate::plan_login::FromNexus::in_dir(dir.path());
    assert_eq!(source.fetch(SessionAgent::Codex, None).await, Ok(None));
    assert!(asked.lock().expect("asked").is_empty());
}

/// Nexus says no: the start stops in its words.
#[tokio::test]
async fn a_refusal_stops_the_start_in_nexus_words() {
    let body = json!({ "error": { "message": "This ChatGPT login ended", "code": "plan_login_reconnect" } });
    let (dir, host, gateway, _) = machine(409, body).await;
    let Err(refused) = host.launch(codex(&gateway, dir.path())).await else {
        panic!("started on another login");
    };
    assert!(refused.contains("This ChatGPT login ended"), "{refused}");
}

/// A machine that runs on another key than its own gets no login: Codex signs in on the machine, as before.
#[tokio::test]
async fn a_machine_on_another_key_starts_as_before() {
    let body = json!({ "error": { "message": "not this machine", "code": "not_machine_token" } });
    let (dir, mut host, gateway, _) = machine(403, body).await;
    Arc::get_mut(&mut host).expect("one host").device_sign_in_wait = Duration::from_millis(300);
    let Err(refused) = host.launch(codex(&gateway, dir.path())).await else {
        panic!("started signed out");
    };
    assert!(refused.contains("not signed in"), "{refused}");
}
