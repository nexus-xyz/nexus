//! A plan launch on a cloud machine whose session names a login that its person connected to Nexus. The Gateway and
//! the agent are fakes, and each token is a fixture.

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
    }
    std::fs::write(&path, cloud.to_string()).expect("cloud.json");
}

fn login() -> Value {
    json!({ "maker": "claude", "token": "fixture-plan", "version": "v1" })
}

/// The agent starts on the login at once, with the machine's own key as the proof, and nothing writes the token down.
#[tokio::test]
async fn a_named_login_starts_claude_on_it() {
    let (dir, host, gateway, asked) = machine(200, login()).await;
    let launch = tokio::time::timeout(SOON, host.launch(request(&gateway, dir.path(), Via::Subscription)))
        .await
        .expect("waited for a sign-in")
        .expect("launched");
    assert_eq!(launch.spawn.env.get(TOKEN).map(String::as_str), Some("fixture-plan"));
    assert!(launch.spawn.args.iter().all(|arg| !arg.contains("fixture-plan")));
    assert!(!format!("{launch:?}").contains("fixture-plan"));
    let asked = asked.lock().expect("asked").clone();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("Bearer nx_test"), "{}", asked[0]);
    for file in files_in(dir.path()) {
        let text = std::fs::read(&file).unwrap_or_default();
        assert!(
            !text.windows(12).any(|part| part == b"fixture-plan"),
            "{} holds the token",
            file.display()
        );
    }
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

/// Nexus says no: the start stops in its words, and the sign-in that is on the machine is not used in its place.
#[tokio::test]
async fn a_refusal_stops_the_start_and_takes_no_other_login() {
    let body = json!({ "error": { "message": "This Claude login ended", "code": "plan_login_reconnect" } });
    let (dir, host, gateway, _) = machine(409, body).await;
    nexus_client::config::write_private(
        &dir.path().join("agent.env"),
        format!("{TOKEN}=fixture-other\n").as_bytes(),
    )
    .expect("agent.env");
    let Err(refused) = host.launch(request(&gateway, dir.path(), Via::Subscription)).await else {
        panic!("started on another login");
    };
    assert!(refused.contains("This Claude login ended"), "{refused}");
}

/// Nexus gives no answer: the host asks once more, then the start stops in plain words. The next one that works starts.
#[tokio::test]
async fn no_answer_from_nexus_stops_the_start_in_plain_words() {
    let body = json!({ "error": { "message": "upstream connect error", "code": "bad_gateway" } });
    let (dir, host, gateway, asked) = machine(502, body).await;
    let Err(refused) = host.launch(request(&gateway, dir.path(), Via::Subscription)).await else {
        panic!("started without an answer");
    };
    assert!(refused.contains(crate::plan_login::UNREACHABLE), "{refused}");
    assert!(!refused.contains("upstream"), "{refused}");
    assert!(asked.lock().expect("asked").len() >= 2, "it asked once more");
}

/// A machine that runs on another key than its own gets no login: it starts as it did before.
#[tokio::test]
async fn a_machine_on_another_key_starts_as_before() {
    let body = json!({ "error": { "message": "not this machine", "code": "not_machine_token" } });
    let (dir, host, gateway, _) = machine(403, body).await;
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
}

/// Codex starts behind `codex-login`, which asks for the token itself: the launch holds none.
#[tokio::test]
async fn a_named_login_puts_codex_behind_its_sign_in() {
    let body = json!({ "maker": "chatgpt", "token": "fixture-plan", "version": "v1", "accountId": "acct_1" });
    let (dir, host, gateway, _) = machine(200, body).await;
    let codex = LaunchRequest {
        agent: SessionAgent::Codex,
        ..request(&gateway, dir.path(), Via::Subscription)
    };
    let launch = tokio::time::timeout(SOON, host.launch(codex))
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
    let (dir, mut host, gateway, _) = machine(200, login()).await;
    Arc::get_mut(&mut host).expect("one host").device_sign_in_wait = Duration::from_millis(300);
    let codex = LaunchRequest {
        agent: SessionAgent::Codex,
        ..request(&gateway, dir.path(), Via::Subscription)
    };
    let Err(refused) = host.launch(codex).await else {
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

/// Anthropic refuses the token during a turn: Nexus hears which token it was, and the session says what to do.
#[tokio::test]
async fn a_login_refused_in_a_turn_is_reported() {
    let (dir, host, gateway, asked) = machine(200, login()).await;
    host.launch(request(&gateway, dir.path(), Via::Subscription))
        .await
        .expect("launched");
    assert_eq!(host.plan_login_refused("t", "API Error: 500"), None);
    let said = host
        .plan_login_refused("t", "OAuth token has expired · Please run /login")
        .expect("the session says it");
    assert!(said.contains("try it again or connect it again"), "{said}");
    tokio::time::timeout(SOON, async {
        while asked.lock().expect("asked").len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("Nexus did not hear of it");
    assert!(asked.lock().expect("asked")[1].contains(r#"{"refused":"v1"}"#));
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
