//! A plan launch on a cloud machine before the app delivered the person's sign-in. Gateway starts the session as soon
//! as the machine's own setup is ready, and the app may write `agent.env` seconds later.

use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::*;

const TOKEN: &str = "CLAUDE_CODE_OAUTH_TOKEN";

/// A Gateway that allows personal plans and opens agent sessions.
async fn gateway() -> String {
    gateway_with(|_, _| None).await
}

/// [`gateway`], where `more` answers a path first, given the path and the whole request.
pub(super) async fn gateway_with(
    more: impl Fn(&str, &str) -> Option<(u16, serde_json::Value)> + Send + Sync + 'static,
) -> String {
    let more = Arc::new(more);
    nexus_client::install_tls();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    nexus_task::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let more = more.clone();
            nexus_task::spawn(async move {
                let mut request = vec![0u8; 64 * 1024];
                let read = stream.read(&mut request).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&request[..read]).into_owned();
                let path = head.split_whitespace().nth(1).unwrap_or("/");
                let (status, body) = more(path, &head).unwrap_or_else(|| match path {
                    "/v1/orgs/settings" => (200, json!({ "agentSubscriptions": true })),
                    "/v1/agents/sessions" => (200, json!({ "id": "ses_1" })),
                    "/v1/models?status=all" => (200, json!({ "data": [] })),
                    _ => (404, json!({})),
                });
                let body = body.to_string();
                let answer = format!(
                    "HTTP/1.1 {status} OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(answer.as_bytes()).await;
            });
        }
    });
    url
}

/// The machine once its setup is ready: `cloud.json`, and no `agent.env` yet.
async fn machine(wait: Duration) -> (tempfile::TempDir, Arc<HeadlessHost>, String) {
    machine_on(gateway().await, wait)
}

/// [`machine`], on a Gateway that runs already.
pub(super) fn machine_on(gateway: String, wait: Duration) -> (tempfile::TempDir, Arc<HeadlessHost>, String) {
    let dir = tempfile::tempdir().expect("host folder");
    std::fs::write(
        dir.path().join("cloud.json"),
        r#"{"machineId":"bx_1","setup":{"repo":"acme/web","grant":"gr_1"}}"#,
    )
    .expect("cloud.json");
    std::fs::write(dir.path().join("setup.json"), r#"{"repo":"acme/web","state":"ready"}"#).expect("setup.json");
    let claude = dir.path().join("claude");
    nexus_workbench::process::write_fake_script(&claude, "#!/bin/sh\nexit 0\n");
    // The machine's own key: the launch asks for the project's secrets with it, and the fake answers none (404).
    let key = json!({ "gateway": gateway, "token": "nx_test", "label": "bx_1" }).to_string();
    nexus_client::config::write_private(
        &dir.path().join(nexus_credentials::machine_key::CREDENTIALS_FILE),
        key.as_bytes(),
    )
    .expect("the machine's key");
    let credentials = crate::files::Credentials {
        gateway: gateway.clone(),
        token: "nx_test".into(),
        org: Some("acme".into()),
        label: "test".into(),
    };
    let mut host = HeadlessHost::new(
        Some(&credentials),
        dir.path().to_path_buf(),
        Hub::new(),
        Shell::sh(),
        true,
        LocalProvidersOptIn::Disabled,
    );
    host.plan_sign_in_wait = wait;
    let home = dir.path().join("home").to_string_lossy().into_owned();
    host.plan_sign_in_env = Some(HashMap::from([("HOME".into(), home)]));
    let _ = host.program_override.set(claude);
    (dir, Arc::new(host), gateway)
}

pub(super) fn request(gateway: &str, dir: &Path, via: Via) -> LaunchRequest {
    LaunchRequest {
        thread_id: "t".into(),
        agent: SessionAgent::Claude,
        cwd: dir.to_path_buf(),
        model: None,
        via,
        required_payer: None,
        provider: None,
        account_dir: None,
        args: Vec::new(),
        scope: format!("{gateway}|acme").into(),
        prompt_counts: None,
        memory_sharing: nexus_agent_memory::Sharing::Off,
    }
}

/// Setup ready, the launch comes, then the app's next poll writes `agent.env`: the agent starts signed in.
#[tokio::test]
async fn a_plan_launch_before_agent_env_waits_and_starts_signed_in() {
    let (dir, host, gateway) = machine(Duration::from_secs(20)).await;
    let launch = nexus_task::spawn(host.launch(request(&gateway, dir.path(), Via::Subscription)));
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(!launch.is_finished(), "the launch did not wait for the sign-in");
    nexus_client::config::write_private(
        &dir.path().join("agent.env"),
        format!("{TOKEN}=fixture-plan\n").as_bytes(),
    )
    .expect("agent.env");
    let launch = launch.await.expect("launch task").expect("launched");
    assert_eq!(launch.spawn.env.get(TOKEN).map(String::as_str), Some("fixture-plan"));
}

/// No sign-in comes: the launch is refused with what to do, never started signed out.
#[tokio::test]
async fn a_plan_launch_with_no_sign_in_is_refused_after_the_wait() {
    let (dir, host, gateway) = machine(Duration::from_millis(300)).await;
    let Err(refused) = host.launch(request(&gateway, dir.path(), Via::Subscription)).await else {
        panic!("started signed out");
    };
    assert!(
        refused.contains("plan sign-in") && refused.contains("Settings › Cloud") && refused.contains("Team API"),
        "{refused}"
    );
}

/// Nexus pays, an extra account has its own folder, and a person who signed in on the machine needs no token: none of
/// these waits.
#[tokio::test]
async fn a_launch_that_needs_no_token_does_not_wait() {
    let (dir, host, gateway) = machine(Duration::from_secs(60)).await;
    let soon = |request| tokio::time::timeout(Duration::from_secs(20), host.launch(request));
    soon(request(&gateway, dir.path(), Via::Nexus))
        .await
        .expect("a run paid by Nexus waited")
        .expect("launched");

    let account = LaunchRequest {
        account_dir: Some(dir.path().join("account")),
        ..request(&gateway, dir.path(), Via::Subscription)
    };
    soon(account).await.expect("an extra account waited").expect("launched");

    let claude = dir.path().join("home/.claude");
    std::fs::create_dir_all(&claude).expect("Claude's folder");
    std::fs::write(claude.join(".credentials.json"), "{}").expect("the machine's own sign-in");
    soon(request(&gateway, dir.path(), Via::Subscription))
        .await
        .expect("the machine's own sign-in waited")
        .expect("launched");
}

/// Codex on the ChatGPT plan: the launch waits while the person enters the device code, then starts once Codex wrote
/// its own `auth.json` on the machine. Nothing of it comes from `agent.env`.
#[tokio::test]
async fn a_codex_plan_launch_waits_for_the_machines_own_sign_in() {
    let (dir, mut host, gateway) = machine(Duration::from_secs(60)).await;
    Arc::get_mut(&mut host).expect("one host").device_sign_in_wait = Duration::from_secs(20);
    let codex = LaunchRequest {
        agent: SessionAgent::Codex,
        ..request(&gateway, dir.path(), Via::Subscription)
    };
    let launch = nexus_task::spawn(host.launch(codex));
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(!launch.is_finished(), "the launch did not wait for Codex's sign-in");
    let folder = dir.path().join("home/.codex");
    std::fs::create_dir_all(&folder).expect("Codex's folder");
    std::fs::write(folder.join("auth.json"), r#"{"tokens":{}}"#).expect("the machine's own sign-in");
    let launch = launch.await.expect("launch task").expect("launched");
    assert!(!launch.spawn.env.contains_key(TOKEN));
}

/// Nobody enters the code: the launch is refused after the wait with what to do, never started signed out.
#[tokio::test]
async fn a_codex_plan_launch_with_no_sign_in_is_refused_after_the_wait() {
    let (dir, mut host, gateway) = machine(Duration::from_secs(60)).await;
    Arc::get_mut(&mut host).expect("one host").device_sign_in_wait = Duration::from_millis(300);
    let codex = LaunchRequest {
        agent: SessionAgent::Codex,
        ..request(&gateway, dir.path(), Via::Subscription)
    };
    let Err(refused) = host.launch(codex).await else {
        panic!("started signed out");
    };
    assert!(
        refused.contains("not signed in on this cloud machine") && refused.contains("new code"),
        "{refused}"
    );
}

/// A session on a token account starts with that account's token, not the default one, and keeps `~/.claude`.
#[tokio::test]
async fn a_token_account_swaps_the_token_and_keeps_the_config_folder() {
    let (dir, host, gateway) = machine(Duration::from_secs(60)).await;
    nexus_client::config::write_private(
        &dir.path().join("agent.env"),
        format!("{TOKEN}=fixture-own\n").as_bytes(),
    )
    .expect("agent.env");
    let picked = nexus_workbench::provision::PlanAccount {
        agent: SessionAgent::Claude,
        id: "c_7".into(),
        token: Some("fixture-picked".into()),
    };
    crate::plan_accounts::apply(dir.path(), &[picked]);
    let account = dir.path().join("accounts/claude/c_7");
    let request = || LaunchRequest {
        account_dir: Some(account.clone()),
        ..request(&gateway, dir.path(), Via::Subscription)
    };
    let launch = host.launch(request()).await.expect("launched");
    assert_eq!(launch.spawn.env.get(TOKEN).map(String::as_str), Some("fixture-picked"));
    let config = launch.spawn.env.get("CLAUDE_CONFIG_DIR");
    assert!(config.is_none_or(|dir| !dir.contains("c_7")), "{config:?}");
    assert!(launch.spawn.args.iter().all(|arg| !arg.contains("fixture-picked")));

    // A file others can read is no sign-in: the launch is refused, not moved to the default account.
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(account.join("agent.env"), std::fs::Permissions::from_mode(0o644)).expect("mode");
    assert!(
        host.launch(request())
            .await
            .is_err_and(|error| error.contains("plan sign-in"))
    );
}

const SECRETS: &str = "/v1/cloud/machines/bx_1/secrets";

/// The machine woke: Nexus still refuses its old key, then the wake writes the new one. The start waits for it, has the
/// project's secrets, and asks everything else with the new key.
#[tokio::test]
async fn a_start_after_a_wake_waits_for_the_new_key_and_has_the_secrets() {
    let heads = Arc::new(std::sync::Mutex::new(Vec::<(String, bool)>::new()));
    let seen = heads.clone();
    let gateway = gateway_with(move |path, head| {
        let fresh = head.contains("nx_fresh");
        seen.lock().expect("heads").push((path.to_string(), fresh));
        match (path, fresh) {
            (_, false) => Some((401, json!({ "error": { "message": "signed out" } }))),
            (SECRETS, true) => Some((200, json!({ "env": { "NPM_TOKEN": "fixture-npm" } }))),
            _ => None,
        }
    })
    .await;
    let (dir, host, gateway) = machine_on(gateway, Duration::from_millis(300));
    let path = dir.path().join(nexus_credentials::machine_key::CREDENTIALS_FILE);
    host.follow_credentials(path.clone());
    let start = host.launch(request(&gateway, dir.path(), Via::Nexus));
    let (launch, ()) = tokio::join!(start, async {
        while heads.lock().expect("heads").is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let key = json!({ "gateway": gateway, "token": "nx_fresh", "label": "bx_1" }).to_string();
        nexus_client::config::write_private(&path, key.as_bytes()).expect("the new key");
    });
    let env = launch.expect("launched").spawn.env;
    assert_eq!(env.get("NPM_TOKEN").map(String::as_str), Some("fixture-npm"));
    let heads = heads.lock().expect("heads");
    assert!(heads.iter().any(|(path, _)| path != SECRETS), "{heads:?}");
    assert!(heads.iter().all(|(path, fresh)| *fresh || path == SECRETS), "{heads:?}");
}

/// A refusal that stays is asked once, and the agent does not start without the secrets: the session says why.
#[tokio::test]
async fn a_start_without_the_projects_secrets_stops_and_says_why() {
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = asked.clone();
    let gateway = gateway_with(move |path, _| {
        (path == SECRETS).then(|| {
            seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            (403, json!({ "error": { "message": "This project is closed" } }))
        })
    })
    .await;
    let (dir, host, gateway) = machine_on(gateway, Duration::from_millis(300));
    let Err(refused) = host.launch(request(&gateway, dir.path(), Via::Nexus)).await else {
        panic!("started without the project's secrets");
    };
    assert!(
        refused.contains("can't start: Nexus did not give this project's secrets"),
        "{refused}"
    );
    assert!(refused.contains("This project is closed"), "{refused}");
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// The picked account's sign-in is not on the machine. The machine knows that by itself, so the person hears it at once,
/// also while Nexus gives no answer.
#[tokio::test]
async fn a_token_account_with_no_sign_in_is_refused_before_nexus_is_asked() {
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = asked.clone();
    let gateway = gateway_with(move |_, _| {
        seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Some((503, json!({})))
    })
    .await;
    let (dir, host, gateway) = machine_on(gateway, Duration::from_millis(300));
    let account = LaunchRequest {
        account_dir: Some(dir.path().join("accounts/claude/c_7")),
        ..request(&gateway, dir.path(), Via::Subscription)
    };
    let Err(refused) = host.launch(account).await else {
        panic!("started on another account");
    };
    assert!(refused.contains("has no plan sign-in"), "{refused}");
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// A Gateway that answers the questions for the project's secrets one after the other with `answers`, the last one
/// again and again, and how many came. `asked` runs at each, with its number from 0.
async fn gateway_with_secrets(
    answers: Vec<(u16, serde_json::Value)>,
    asked: impl Fn(usize) + Send + Sync + 'static,
) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = count.clone();
    let gateway = gateway_with(move |path, _| {
        (path == SECRETS).then(|| {
            let at = seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            asked(at);
            answers[at.min(answers.len() - 1)].clone()
        })
    })
    .await;
    (gateway, count)
}

fn npm(value: &str) -> (u16, serde_json::Value) {
    (200, json!({ "env": { "NPM_TOKEN": value } }))
}

/// A start may wait long for a sign-in, so the agent gets the project's secrets as they are right before it starts. When
/// Nexus is away for a moment then, the start waits as it does at the beginning.
#[tokio::test]
async fn a_start_has_the_secrets_as_they_are_right_before_it() {
    let away = (503, json!({ "error": { "message": "not ready" } }));
    for (answers, asks) in [
        (vec![npm("first"), npm("second")], 2),
        (vec![npm("first"), away, npm("second")], 3),
    ] {
        let (gateway, count) = gateway_with_secrets(answers, |_| {}).await;
        let (dir, host, gateway) = machine_on(gateway, Duration::from_millis(300));
        let launch = host.launch(request(&gateway, dir.path(), Via::Nexus)).await;
        let env = launch.expect("launched").spawn.env;
        assert_eq!(env.get("NPM_TOKEN").map(String::as_str), Some("second"));
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), asks);
    }
}

/// Nexus gives the secrets at the beginning of the start and refuses them for good at its end: no agent starts.
#[tokio::test]
async fn a_start_whose_secrets_are_refused_at_its_end_stops_and_says_why() {
    let closed = (403, json!({ "error": { "message": "This project is closed" } }));
    let (gateway, count) = gateway_with_secrets(vec![npm("first"), closed], |_| {}).await;
    let (dir, host, gateway) = machine_on(gateway, Duration::from_millis(300));
    let Err(refused) = host.launch(request(&gateway, dir.path(), Via::Nexus)).await else {
        panic!("started without the project's secrets");
    };
    assert!(refused.contains("This project is closed"), "{refused}");
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 2);
}

/// The picked account's sign-in changes while the start asks Nexus: the agent gets the one that is there at its end, and
/// does not start when there is none.
#[tokio::test]
async fn a_token_account_starts_with_the_sign_in_it_has_right_before() {
    for replaced in [true, false] {
        let file = Arc::new(OnceLock::<PathBuf>::new());
        let at = file.clone();
        let (gateway, _) = gateway_with_secrets(vec![npm("npm")], move |asked| {
            let file = at.get().expect("the account");
            if asked == 0 && replaced {
                let text = format!("{TOKEN}=fixture-new\n");
                nexus_client::config::write_private(file, text.as_bytes()).expect("replaced");
            } else if asked == 0 {
                std::fs::remove_file(file).expect("removed");
            }
        })
        .await;
        let (dir, host, gateway) = machine_on(gateway, Duration::from_millis(300));
        let picked = nexus_workbench::provision::PlanAccount {
            agent: SessionAgent::Claude,
            id: "c_7".into(),
            token: Some("fixture-picked".into()),
        };
        crate::plan_accounts::apply(dir.path(), &[picked]);
        let account = dir.path().join("accounts/claude/c_7");
        file.set(account.join("agent.env")).expect("set once");
        let started = host
            .launch(LaunchRequest {
                account_dir: Some(account),
                ..request(&gateway, dir.path(), Via::Subscription)
            })
            .await;
        match (replaced, started) {
            (true, Ok(launch)) => {
                assert_eq!(launch.spawn.env.get(TOKEN).map(String::as_str), Some("fixture-new"));
            }
            (false, Err(refused)) => assert!(refused.contains("has no plan sign-in"), "{refused}"),
            (_, Ok(_)) => panic!("started on another sign-in"),
            (true, Err(refused)) => panic!("{refused}"),
        }
    }
}

/// Every value that Nexus gives an agent's run is known to the host, whatever its name is. The first answer counts too:
/// what it gave may be on the machine already.
#[tokio::test]
async fn a_start_teaches_the_host_what_nexus_gave() {
    const URL: &str = "postgres://app:synthetic-part-one@db.invalid/x";
    let answer = |value: &str| {
        (
            200,
            json!({ "env": { "DATABASE_URL": value, "PLAIN_NAME": "synthetic-plain-two" } }),
        )
    };
    let answers = vec![answer("synthetic-earlier-three"), answer(URL)];
    let (gateway, _) = gateway_with_secrets(answers, |_| {}).await;
    let (dir, host, gateway) = machine_on(gateway, Duration::from_millis(300));
    let launch = host.launch(request(&gateway, dir.path(), Via::Nexus)).await;
    let env = launch.expect("launched").spawn.env;
    assert_eq!(env.get("DATABASE_URL").map(String::as_str), Some(URL));
    let page =
        json!({ "content": format!("a {URL} b synthetic-plain-two c synthetic-earlier-three d synthetic-part-one") });
    let clean = host.redact_mcp_body(page).await.expect("an answer");
    assert_eq!(clean["content"], "a [redacted] b [redacted] c [redacted] d [redacted]");
}
