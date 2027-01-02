//! The background service with no desktop app: nothing here is an app, and nothing hands the service a sign-in. It is
//! a process of its own, started as at login or by the CLI, and reads what the app saved ([`SavedByApp`]).
//!
//! - A schedule that is on keeps it up, and its run starts, works and ends.
//! - A client that says nothing of a sign-in, as the CLI does, starts a session on the saved sign-in, with the MCP
//!   servers from Settings, and answers its question.
//! - An agent's tools: the service watches a pull request and stays up for it, and starts a browser of its own. A note
//!   and a secret, which need the app, are refused at once and say so, also while only the CLI is connected.
//! - The service and an older app take turns, and what the app saved stays as it was.
//! - While Nexus is away, a person who was signed in here sees their sessions at once.
//!
//! Its agents are the stand-in `claude`, and Gateway a stand-in on a loopback port. No network.

// The service's socket and signals are Unix only.
#![cfg(unix)]

mod common;
#[path = "desktop_closed/incognito.rs"]
mod incognito;
#[path = "desktop_closed/keeps_nothing.rs"]
mod keeps_nothing;
#[path = "desktop_closed/shells.rs"]
mod shells;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use nexus_desktop_core::settings_file::SettingsFile;
use nexus_host::own_account::{Org, Saved, Source};
use nexus_host::server::SignInBody;
use nexus_remote::client::{self, Connection};
use nexus_remote::local::LocalService;
use nexus_workbench::event::{PermissionMode, SessionAgent, TurnStatus, Via, WbEvent};
use nexus_workbench::schedules::{RunStatus, Schedule, When};
use nexus_workbench::store::Store;
use nexus_workbench::{mcp_launch, mcp_servers};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::Message;

const SAVED_TOKEN: &str = "nxc_saved_by_the_app";
/// The service's own flags, for [`the_service_process`]. Its folders have no spaces.
const FLAGS: &str = "NEXUS_TEST_SERVICE_FLAGS";
const GATEWAY: &str = "NEXUS_TEST_SAVED_GATEWAY";

/// The folder with what the app saved: its credential store as a file, and its settings.
const SAVED_IN: &str = "NEXUS_TEST_SAVED_IN";

/// What the desktop binary reads from the app's settings and credential store.
struct SavedByApp {
    gateway: String,
    folder: PathBuf,
}

impl Source for SavedByApp {
    fn saved(&self) -> Option<Saved> {
        let vault = nexus_desktop_core::secrets::Vault::File(self.folder.join("vault.json"));
        Some(Saved {
            gateway: self.gateway.clone(),
            token: vault.get_own(&self.gateway)?.into(),
        })
    }

    fn sign_in(&self, saved: &Saved, org: &Org) -> Option<SignInBody> {
        let settings = nexus_desktop_core::settings::load(&self.folder.join("settings.json"));
        serde_json::from_value(json!({
            "gateway": saved.gateway,
            "token": saved.token.as_str(),
            "scope": org.scope(&saved.gateway),
            "mcp": { "servers": settings.mcp_servers },
        }))
        .ok()
    }
}

/// Not a test of its own: [`service`] starts this binary with it, as the service's process.
#[test]
fn the_service_process() {
    let read = |name| std::env::var(name).ok();
    let (Some(flags), Some(gateway), Some(folder)) = (read(FLAGS), read(GATEWAY), read(SAVED_IN)) else {
        return;
    };
    let settings = Path::new(&folder).join("settings.json");
    nexus_host::local::set_own_account(Arc::new(SavedByApp {
        gateway,
        folder: folder.into(),
    }));
    nexus_host::local::set_settings(SettingsFile { path: settings });
    nexus_host::lifetime::set_keep_running(Arc::new(|| true));
    nexus_host::keeps_nothing::set_policy(keeps_nothing::allows_local_cache);
    let flags: Vec<String> = flags.split_whitespace().map(String::from).collect();
    std::process::exit(nexus_host::local::main(&flags));
}

fn service(root: &Path, gateway: &str, idle_exit: Duration) -> LocalService {
    for folder in ["home", "memory", "repo", "saved"] {
        std::fs::create_dir_all(root.join(folder)).expect("fixture folder");
    }
    // A newer app wrote the settings: the service does not know one of them.
    let vault = json!({ gateway: SAVED_TOKEN, "https://other.test": "nxc_another" });
    let settings = json!({ "mcpServers": [{ "name": "tracker", "url": "https://tracker.test/mcp" }], "aNewerSetting": 1,
                "watchPullRequests": true });
    for (file, saved) in [("vault.json", vault), ("settings.json", settings)] {
        std::fs::write(root.join("saved").join(file), saved.to_string()).expect("what the app saved");
    }
    let this = std::env::current_exe().expect("test binary");
    let env = [
        (GATEWAY, gateway.to_string()),
        (SAVED_IN, root.join("saved").display().to_string()),
        ("HOME", root.join("home").display().to_string()),
        // No login shell to ask for `PATH`.
        ("SHELL", String::new()),
        ("NEXUS_CLAUDE_BIN", env!("CARGO_BIN_EXE_fake-claude").to_string()),
        ("FAKE_CLAUDE_DIR", root.join("memory").display().to_string()),
        ("FAKE_LAUNCH_RECORD", root.join("launch.json").display().to_string()),
        // The agents' made-up credentials for the app's socket, which a test calls with.
        ("FAKE_RECORD_SECRETS", "1".into()),
        ("PATH", format!("{}:/usr/bin:/bin", root.join("bin").display())),
        ("NEXUS_BROWSER", root.join("bin").join("browser").display().to_string()),
    ];
    LocalService {
        program: "/bin/sh".into(),
        command: [
            "-c",
            &format!("{FLAGS}=\"$*\" exec \"$0\" --exact the_service_process --nocapture"),
            &this.display().to_string(),
        ]
        .map(String::from)
        .into(),
        data: root.join("data"),
        protected_credentials: None,
        socket: root.join("run").join("s.sock"),
        worktrees: Some(root.join("wt")),
        reviews: Some(root.join("rv")),
        idle_exit,
        app_program: Some("/opt/nexus/nexus-desktop".into()),
        env: env.map(|(name, value)| (name.to_string(), value)).into(),
        version: None,
        sign_in: Arc::new(|| None),
    }
}

/// Ends the service and removes its folder when the test ends, passed or not.
struct Ends(LocalService, PathBuf);

impl Drop for Ends {
    fn drop(&mut self) {
        if let Some(pid) = self.0.running() {
            let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), nix::sys::signal::Signal::SIGTERM);
            for _ in 0..200 {
                if self.0.running().is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
}

/// Gateway's stand-in: it names the sign-in's organization, and keeps each request line with its `Authorization`.
struct Gateway {
    url: String,
    seen: Arc<Mutex<Vec<(String, String)>>>,
    mood: Arc<Mutex<Mood>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mood {
    Answers,
    /// It takes every request and answers none, as on a very slow network.
    Silent,
    /// The sign-in is no longer good.
    Refuses,
}

impl Gateway {
    async fn start() -> Gateway {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("port");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let mood = Arc::new(Mutex::new(Mood::Answers));
        nexus_task::spawn({
            let (seen, mood) = (seen.clone(), mood.clone());
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    nexus_task::spawn(answer(stream, seen.clone(), mood.clone()));
                }
            }
        });
        Gateway { url, seen, mood }
    }

    fn turns(&self, mood: Mood) {
        *self.mood.lock().expect("mood") = mood;
    }

    fn session_opens(&self) -> Vec<String> {
        let seen = self.seen.lock().expect("requests");
        seen.iter()
            .filter(|(line, _)| line.starts_with("POST /v1/agents/sessions "))
            .map(|(_, authorization)| authorization.clone())
            .collect()
    }
}

async fn answer(mut stream: tokio::net::TcpStream, seen: Arc<Mutex<Vec<(String, String)>>>, mood: Arc<Mutex<Mood>>) {
    let mut request = Vec::new();
    let mut chunk = [0u8; 4096];
    let (head, authorization) = loop {
        match stream.read(&mut chunk).await {
            Ok(read) if read > 0 => request.extend_from_slice(&chunk[..read]),
            _ => return,
        }
        let text = String::from_utf8_lossy(&request).to_string();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let header = |name: &str| {
            head.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.eq_ignore_ascii_case(name).then(|| value.trim().to_string())
            })
        };
        let length: usize = header("content-length").and_then(|n| n.parse().ok()).unwrap_or(0);
        if body.len() >= length {
            break (head.to_string(), header("authorization").unwrap_or_default());
        }
    };
    let line = head.lines().next().unwrap_or_default().to_string();
    let mood = || *mood.lock().expect("mood");
    while mood() == Mood::Silent {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (status, body) = if mood() == Mood::Refuses {
        (
            "401 Unauthorized",
            r#"{"error":{"message":"signed out","code":"unauthorized"}}"#,
        )
    } else if line.starts_with("GET /v1/tenants/me ") {
        // Slow enough that a client always comes before the service knows its organization.
        tokio::time::sleep(Duration::from_millis(700)).await;
        ("200 OK", r#"{"tenant":{"id":"t_1","slug":"acme"}}"#)
    } else if line.contains("/token ") || line.contains("tools-token ") {
        (
            "404 Not Found",
            r#"{"error":{"message":"no such endpoint","code":"not_found"}}"#,
        )
    } else {
        ("200 OK", r#"{"id":"ns_local","data":[]}"#)
    };
    seen.lock().expect("requests").push((line, authorization));
    let reply = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(reply.as_bytes()).await;
}

/// `look`, again and again until it finds something.
async fn eventually<T>(what: &str, within: Duration, mut look: impl AsyncFnMut() -> Option<T>) -> T {
    let found = tokio::time::timeout(within, async {
        loop {
            if let Some(found) = look().await {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    found.unwrap_or_else(|_| panic!("timed out: {what}"))
}

/// A client as the CLI is: this person's token, and no word of a sign-in.
async fn plain_client(local: &LocalService) -> Connection {
    connect(local, None).await
}

async fn connect(local: &LocalService, sign_in: Option<&Value>) -> Connection {
    let token = std::fs::read_to_string(local.data.join("token")).expect("the service's token");
    let stream = tokio::net::UnixStream::connect(&local.socket).await.expect("socket");
    let opened = client::open(Box::new(stream), token.trim(), sign_in).await;
    let (connection, _, mut pushes) = opened.unwrap_or_else(|error| panic!("{error:?}"));
    // A connection ends at the first push nobody takes.
    nexus_task::spawn(async move { while pushes.recv().await.is_some() {} });
    connection
}

fn due_schedule(project: &str, now: i64) -> Schedule {
    Schedule {
        id: "s_nightly".into(),
        project_id: project.into(),
        title: "Nightly triage".into(),
        prompt: "write the triage".into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::AcceptEdits,
        effort: None,
        via: Via::Nexus,
        worktree: false,
        repo: None,
        when: When::Interval { minutes: 60 },
        enabled: true,
        max_runs_per_day: 5,
        catch_up: true,
        created_at: now,
        created_by: None,
        anchor: now,
        next_run_at: Some(now),
        day: 0,
        runs_on_day: 0,
        runs: Vec::new(),
        webhook: false,
        moved: None,
        turned_on: None,
        kept_by: None,
        overlap: Default::default(),
        timeout_minutes: None,
        queued: None,
        active: Vec::new(),
        alerted_at: None,
        newer: false,
        extra: Default::default(),
    }
}

/// The host starts due runs once a minute, so this takes about a minute. The service's idle time is far shorter: the
/// schedule alone keeps it up, before its run and after it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_schedule_runs_with_the_desktop_closed() {
    let root = common::root("closed-run");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(5));
    let _ends = Ends(local.clone(), root.clone());
    let scope = format!("{}|acme", gateway.url);
    std::fs::create_dir_all(&local.data).expect("data folder");
    let database = local.data.join("workbench.sqlite3");
    let now = nexus_workbench::now_ms();
    {
        // What the app left behind: a project, and a schedule that is due.
        let store = Store::open(&database).expect("store");
        let project = store.add_project(&root.join("repo"), now).expect("project");
        store
            .save_schedule(&scope, &due_schedule(&project.id, now))
            .expect("schedule");
    }

    local.start().await.expect("the service starts");
    let pid = local.running().expect("the service runs");
    let written = root.join("repo").join("msg-1.txt");
    eventually("the scheduled run", Duration::from_secs(90), async || {
        written.exists().then_some(())
    })
    .await;

    let run = eventually("the run's session ends its turn", Duration::from_secs(20), async || {
        let store = Store::open_reading(&database).ok()?;
        let (_, schedule) = store.schedules(&scope).ok()?.pop()?;
        let run = schedule.runs.first()?.clone();
        let events = store.events_after(run.thread_id.as_deref()?, 0).ok()?;
        let end = events.iter().find_map(|stored| match &stored.event {
            WbEvent::TurnEnd { status, .. } => Some(*status),
            _ => None,
        })?;
        Some((run.status, end))
    })
    .await;
    assert_eq!(run, (RunStatus::Started, TurnStatus::Completed));
    assert_eq!(gateway.session_opens(), [format!("Bearer {SAVED_TOKEN}")]);

    // The next run is an hour away, and nothing else holds the service.
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_eq!(local.running(), Some(pid), "the service stopped with a schedule on");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plain_client_works_with_the_desktop_closed() {
    let root = common::root("closed-cli");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(600));
    a_plain_client_works(root, gateway, local).await;
}

/// One call on version 2 of the core protocol, as an app on this computer.
async fn call_v2(local: &LocalService, call: &str, args: Value) -> Value {
    let access = local.start_and_locate().await.expect("the service");
    let stream = access.connect().await.expect("a connection");
    let opened = tokio_tungstenite::client_async("ws://localhost/", stream).await;
    let (mut socket, _) = opened.expect("a WebSocket");
    let hello = json!({"hello": {"protocol": 2, "token": access.token}});
    for frame in [hello, json!({"id": 1, "call": call, "args": args})] {
        socket.send(Message::text(frame.to_string())).await.expect("sent");
    }
    loop {
        if let Message::Text(text) = socket.next().await.expect("a frame").expect("a frame") {
            let frame: Value = serde_json::from_str(&text).expect("JSON");
            if frame["id"] == 1 {
                return frame;
            }
        }
    }
}

/// The same with the engine's own program, which another app signed in once and asked to keep it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plain_client_works_with_the_sign_in_that_the_engine_kept() {
    let root = common::root("closed-named");
    let gateway = Gateway::start().await;
    let mut local = service(&root, &gateway.url, Duration::from_secs(600));
    let settings = root.join("saved").join("settings.json").display().to_string();
    local.program = env!("CARGO_BIN_EXE_nexus-host").into();
    local.command = ["local", "--settings", &settings, "--gateway", &gateway.url]
        .map(String::from)
        .into();
    let vault = root.join("saved").join("vault.json");
    std::fs::remove_file(&vault).expect("this app saved no sign-in");
    // The file beside the settings on every system, and never this computer's own store.
    local.env.push(("NEXUS_DESKTOP_KEYCHAIN".into(), "file".into()));
    let sign_in = json!({"gateway": gateway.url, "token": SAVED_TOKEN, "org": "acme", "keep": true});
    assert_eq!(call_v2(&local, "signInEngine", sign_in).await["ok"], json!({}));
    assert_eq!(local.stop().await, Ok(true));
    assert_eq!(files_with(&local.data, SAVED_TOKEN), Vec::<PathBuf>::new());
    a_plain_client_works(root, gateway, local).await;
}

/// The agent goes on when its person moves to another organization, and stops for someone else.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_persons_sign_in_stops_the_agents_and_another_organization_does_not() {
    let root = common::root("closed-person");
    let gateway = Gateway::start().await;
    let mut local = service(&root, &gateway.url, Duration::from_secs(600));
    let _ends = Ends(local.clone(), root.clone());
    local.program = env!("CARGO_BIN_EXE_nexus-host").into();
    let settings = root.join("saved/settings.json").display().to_string();
    local.command = ["local", "--settings", &settings].map(String::from).into();
    let sign_in = async |person: &str, token: &str, org: &str| {
        let args = json!({"gateway": gateway.url, "token": token, "org": org, "person": person});
        assert_eq!(call_v2(&local, "signInEngine", args).await["ok"], json!({}));
    };
    sign_in("usr_1", SAVED_TOKEN, "acme").await;

    let cli = plain_client(&local).await;
    let path = json!({ "path": root.join("repo") });
    let project = cli.call("wb_project_add", path).await.expect("project");
    let start = json!({
        "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
        "effort": null, "via": "nexus", "text": "slow", "images": [], "worktree": null,
    });
    let session = cli.call("wb_thread_create", start).await.expect("a session")["id"].clone();
    let log = async || {
        let args = json!({ "threadId": session, "afterSeq": 0 });
        let events = cli.call("wb_thread_events", args).await.ok()?;
        events.as_array().cloned()
    };
    let has = |events: &[Value], kind: &str| events.iter().any(|event| event["event"]["kind"] == kind);
    eventually("the turn", Duration::from_secs(20), async || {
        log().await.filter(|events| has(events, "turnStart"))
    })
    .await;

    sign_in("usr_1", "nxc_their_other_organization", "other").await;
    sign_in("usr_1", SAVED_TOKEN, "acme").await;
    assert!(!has(&log().await.expect("its log"), "turnEnd"), "it goes on");

    sign_in("usr_2", "nxc_someone_else", "acme").await;
    let events = log().await.expect("its log");
    let end = events.iter().find(|event| event["event"]["kind"] == "turnEnd");
    assert_eq!(end.expect("it ended")["event"]["status"], "interrupted");
    let said = |event: &Value| event["event"]["noticeKind"]["type"] == "signedOut";
    assert!(events.iter().any(said), "{events:?}");
    cli.close();
}

/// A signed-in engine with an agent that never ends: what it left running comes again each time it is ended.
#[cfg(target_os = "linux")]
struct Stuck {
    root: PathBuf,
    local: LocalService,
    cli: Connection,
    session: Value,
    /// The agent ends once this folder is gone. The test removes it in every case.
    again: PathBuf,
    comes_again: tokio::process::Child,
    _ends: Ends,
    _gateway: Gateway,
}

#[cfg(target_os = "linux")]
async fn stuck(name: &str) -> Stuck {
    use nexus_workbench::run_mark::RUN_VAR;
    let root = common::root(name);
    let gateway = Gateway::start().await;
    let mut local = service(&root, &gateway.url, Duration::from_secs(600));
    let ends = Ends(local.clone(), root.clone());
    let settings = root.join("saved/settings.json").display().to_string();
    local.program = env!("CARGO_BIN_EXE_nexus-host").into();
    local.command = ["local", "--settings", &settings, "--gateway", &gateway.url]
        .map(String::from)
        .into();
    std::fs::remove_file(root.join("saved/vault.json")).expect("this app saved no sign-in");
    local.env.push(("NEXUS_DESKTOP_KEYCHAIN".into(), "file".into()));
    let sign_in = json!({"gateway": gateway.url, "token": SAVED_TOKEN, "org": "acme", "keep": true});
    assert_eq!(call_v2(&local, "signInEngine", sign_in).await["ok"], json!({}));

    let cli = plain_client(&local).await;
    let path = json!({ "path": root.join("repo") });
    let project = cli.call("wb_project_add", path).await.expect("project");
    let start = json!({
        "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
        "effort": null, "via": "nexus", "text": "slow keepchild", "images": [], "worktree": null,
    });
    let session = cli.call("wb_thread_create", start).await.expect("a session")["id"].clone();
    let run = eventually("the agent", Duration::from_secs(20), async || {
        let pids = std::fs::read_to_string(root.join("repo/keepchild.pids")).ok()?;
        nexus_process_tree::env_value(pids.split_whitespace().next()?.parse().ok()?, RUN_VAR)
    })
    .await;
    let again = root.join("again");
    std::fs::create_dir(&again).expect("folder");
    let comes_again = nexus_workbench::process::async_command("sh")
        .args(["-c", r#"while [ -d "$1" ]; do env "$2" sleep 1; done"#, "sh"])
        .arg(&again)
        .arg(format!("{RUN_VAR}={run}"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("sh");
    Stuck {
        root,
        local,
        cli,
        session,
        again,
        comes_again,
        _ends: ends,
        _gateway: gateway,
    }
}

/// The account is gone all the same, and a message sent meanwhile starts no agent, also not later.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_out_counts_when_an_agent_does_not_end() {
    let test = async {
        let mut stuck = stuck("closed-stuck").await;
        let (saved, memory) = (stuck.root.join("saved"), stuck.root.join("memory"));
        let none = Vec::<PathBuf>::new();
        assert_ne!(files_with(&saved, SAVED_TOKEN), none, "it is kept");
        let answer = call_v2(&stuck.local, "signOutEngine", json!({})).await;
        assert_eq!(answer["ok"], json!({ "stillRunning": [stuck.session] }));
        assert_eq!(files_with(&saved, SAVED_TOKEN), none);

        let message = json!({ "threadId": stuck.session, "text": "after the end", "images": [] });
        let sent = stuck.cli.call("wb_thread_send", message);
        let ends = async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            std::fs::remove_dir(&stuck.again).expect("removed");
            stuck.comes_again.wait().await.expect("it ended");
        };
        let (sent, ()) = tokio::join!(sent, ends);
        assert!(sent.is_err(), "{sent:?}");
        // What the agent was told is in its own folder.
        assert_ne!(files_with(&memory, "slow keepchild"), none);
        assert_eq!(files_with(&memory, "after the end"), none);
        stuck.cli.close();
    };
    let limit = Duration::from_secs(55);
    tokio::time::timeout(limit, test).await.expect("it takes too long");
}

/// The engine goes on trying to end the agent, and that keeps no stop of the engine.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_engine_stops_when_an_agent_does_not_end() {
    let test = async {
        let stuck = stuck("closed-stuck-stop").await;
        let answer = call_v2(&stuck.local, "signOutEngine", json!({})).await;
        assert_eq!(answer["ok"], json!({ "stillRunning": [stuck.session] }));
        stuck.cli.close();
        let pid = stuck.local.running().expect("the engine runs");
        let stat = format!("/proc/{pid}/stat");
        let pid = nix::unistd::Pid::from_raw(pid);
        nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM).expect("the stop");
        eventually("the engine's end", Duration::from_secs(20), async || {
            // The process, which can outlive its lock. One that ended shows until its parent has read that.
            let stat = std::fs::read_to_string(&stat).unwrap_or_default();
            (stat.is_empty() || stat.contains(") Z ")).then_some(())
        })
        .await;
    };
    let limit = Duration::from_secs(55);
    tokio::time::timeout(limit, test).await.expect("it takes too long");
}

/// The name of the small file beside the settings that says which sign-in the engine in `data` keeps.
fn small_file(data: &Path) -> String {
    use sha2::{Digest as _, Sha256};
    std::fs::create_dir_all(data).expect("the engine's folder");
    let data = data.canonicalize().expect("the engine's folder");
    let digest = Sha256::digest(data.as_os_str().as_encoded_bytes());
    let name: String = digest[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    format!("engine-sign-in-{name}.json")
}

const CALLS_AT: &str = "TEST_AGENT_CALLS_AT";
const CALLS_TOKEN: &str = "TEST_AGENT_CALLS_TOKEN";

/// Not a test of its own: the agent of the test below runs this binary with it, and it calls the engine as an app does.
#[tokio::test]
async fn an_agents_calls_to_the_engine() {
    let read = |name| std::env::var(name).ok();
    let (Some(socket), Some(token)) = (read(CALLS_AT), read(CALLS_TOKEN)) else {
        return;
    };
    let token = std::fs::read_to_string(token).unwrap_or_default();
    let call = async |call: &str, args: Value| {
        let stream = tokio::net::UnixStream::connect(&socket).await.ok()?;
        let (mut socket, _) = tokio_tungstenite::client_async("ws://localhost/", stream).await.ok()?;
        let hello = json!({"hello": {"protocol": 2, "token": token.trim()}});
        for frame in [hello, json!({"id": 1, "call": call, "args": args})] {
            socket.send(Message::text(frame.to_string())).await.ok()?;
        }
        while let Some(Ok(message)) = socket.next().await {
            if let Message::Text(text) = message
                && let Ok(frame) = serde_json::from_str::<Value>(&text)
                && frame["id"] == 1
            {
                return frame.get("ok").map(|_| ());
            }
        }
        None
    };
    let gateway = read(GATEWAY).expect("the engine's Gateway");
    let sign_in = json!({"gateway": gateway, "token": "nxc_the_agents", "org": "theirs"});
    let signed_in = call("signInEngine", sign_in).await.is_some();
    // A sign-out ends every agent, this one too. So one that can sign in does not try.
    let signed_out = !signed_in && call("signOutEngine", json!({})).await.is_some();
    println!("signed in: {signed_in}, signed out: {signed_out}");
}

/// What an agent reaches of the kept sign-in, in the agent sandbox and with it off. The token opens the engine's calls,
/// so an agent without it neither signs the engine in nor out. With the sandbox off, it runs as the person and signs in.
/// The agent starts first, and the engine keeps the sign-in while it runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_in_the_sandbox_reaches_neither_the_kept_sign_in_nor_the_engines_token() {
    for sandbox in ["off", "on"] {
        let root = common::root(&format!("closed-reach-{sandbox}"));
        let gateway = Gateway::start().await;
        let mut local = service(&root, &gateway.url, Duration::from_secs(600));
        let _ends = Ends(local.clone(), root.clone());
        let saved = root.join("saved");
        local.program = env!("CARGO_BIN_EXE_nexus-host").into();
        let settings = saved.join("settings.json").display().to_string();
        local.command = ["local", "--settings", &settings, "--gateway", &gateway.url]
            .map(String::from)
            .into();
        std::fs::remove_file(saved.join("vault.json")).expect("this app saved no sign-in");
        let reached = root.join("reached");
        // The kept entry is in the last file on Linux only. A Mac has it in the Keychain.
        let files = [
            local.data.join("token"),
            saved.join(small_file(&local.data)),
            saved.join("vault.json"),
        ];
        let files = &files[..if cfg!(target_os = "linux") { 3 } else { 2 }];
        // The engine also starts the agent's program for its version. Only the start of a session says what it could read.
        let looks: String = files
            .iter()
            .map(|file| {
                let (file, reached) = (file.display(), reached.display());
                format!("[ -n \"$(cat '{file}')\" ] && echo '{file}' >> '{reached}'\n")
            })
            .collect();
        // Then it puts a file of its own in the place of each, and writes to each.
        let writes: String = files
            .iter()
            .map(|file| {
                let file = file.display();
                format!(
                    "echo by-an-agent > '{file}.new' && mv -f '{file}.new' '{file}'\necho by-an-agent >> '{file}'\n"
                )
            })
            .collect();
        let agent = env!("CARGO_BIN_EXE_fake-claude");
        // It looks and calls once the engine has kept the sign-in, after its turn.
        let (go, called) = (root.join("go"), root.join("called"));
        let this = std::env::current_exe().expect("test binary");
        let calls = format!(
            "(for i in $(seq 300); do [ -e '{go}' ] && break; sleep 0.1; done; mkdir '{called}.once' || exit; {looks}
             {CALLS_AT}='{socket}' {CALLS_TOKEN}='{token}' {GATEWAY}='{gateway}' \\
             '{this}' --exact an_agents_calls_to_the_engine --nocapture > '{called}.part'
             {writes} mv '{called}.part' '{called}') < /dev/null > /dev/null 2>&1 &\n",
            go = go.display(),
            called = called.display(),
            socket = local.socket.display(),
            token = files[0].display(),
            gateway = gateway.url,
            this = this.display(),
        );
        let looks = format!("echo started >> '{}'\n{calls}", reached.display());
        let script = format!("case \"$*\" in *permission-prompt-tool*)\n{looks};;\nesac\nexec '{agent}' \"$@\"");
        program(&root, "agent", &script);
        local.env.retain(|(name, _)| name != "NEXUS_CLAUDE_BIN");
        local.env.extend([
            (
                "NEXUS_CLAUDE_BIN".into(),
                root.join("bin").join("agent").display().to_string(),
            ),
            ("NEXUS_DESKTOP_KEYCHAIN".into(), "file".into()),
            ("NEXUS_DESKTOP_AGENT_SANDBOX".into(), sandbox.into()),
        ]);
        let sign_in = async |keep: bool| {
            let args = json!({"gateway": gateway.url, "token": SAVED_TOKEN, "org": "acme", "keep": keep});
            assert_eq!(call_v2(&local, "signInEngine", args).await["ok"], json!({}));
        };
        sign_in(false).await;

        let cli = plain_client(&local).await;
        let path = json!({ "path": root.join("repo") });
        let project = cli.call("wb_project_add", path).await.expect("project");
        let start = json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "hello", "images": [], "worktree": null,
        });
        let session = cli.call("wb_thread_create", start).await.expect("a session")["id"].clone();
        let end = eventually("the turn's end", Duration::from_secs(20), async || {
            let args = json!({ "threadId": session, "afterSeq": 0 });
            let events = cli.call("wb_thread_events", args).await.ok()?;
            let ends = |event: &&Value| event["event"]["kind"] == "turnEnd";
            events.as_array()?.iter().find(ends).cloned()
        })
        .await;
        cli.close();
        let read = || std::fs::read_to_string(&reached).unwrap_or_default();
        // A Linux computer may have no working bubblewrap. Then the agent does not start.
        if sandbox == "on" && cfg!(target_os = "linux") && end["event"]["status"] != "completed" {
            assert_eq!(read(), "", "{end}");
            // On GitHub an installed one works, so a skip there would hide a fault.
            let on_github = std::env::var_os("GITHUB_ACTIONS").is_some();
            assert!(!(on_github && Path::new("/usr/bin/bwrap").exists()), "{end}");
            eprintln!("Sandbox part skipped: this computer cannot start the sandbox.");
            continue;
        }
        assert_eq!(end["event"]["status"], "completed", "{end}");
        assert_eq!(read(), "started\n", "sandbox {sandbox}");
        // The files are new after the first, and take the place of the earlier ones after the second.
        sign_in(true).await;
        sign_in(true).await;
        for file in files {
            assert!(file.exists(), "{}", file.display());
        }

        let contents = || files.iter().map(|file| std::fs::read(file).ok()).collect::<Vec<_>>();
        let before = contents();
        std::fs::write(&go, "").expect("the calls may start");
        let said = eventually("the agent's calls", Duration::from_secs(30), async || {
            std::fs::read_to_string(&called).ok()
        })
        .await;
        let can = sandbox == "off";
        assert!(
            said.contains(&format!("signed in: {can}, signed out: false")),
            "sandbox {sandbox}: {said}"
        );
        for ((file, before), after) in files.iter().zip(before).zip(contents()) {
            let changed = after != before;
            assert_eq!(changed, can, "sandbox {sandbox}: {}", file.display());
        }
        let reached = read();
        let reached: BTreeSet<&str> = reached.lines().collect();
        let files = files.iter().filter(|_| sandbox == "off");
        let files: Vec<String> = files.map(|file| file.display().to_string()).collect();
        let expected = files.iter().map(String::as_str).chain(["started"]).collect();
        assert_eq!(reached, expected, "sandbox {sandbox}");
    }
}

async fn a_plain_client_works(root: PathBuf, gateway: Gateway, local: LocalService) {
    let _ends = Ends(local.clone(), root.clone());
    local.start().await.expect("the service starts");

    let cli = plain_client(&local).await;
    let path = json!({ "path": root.join("repo") });
    let project = cli.call("wb_project_add", path).await.expect("project");
    let start = json!({
        "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
        "effort": null, "via": "nexus", "text": "use a tool", "images": [], "worktree": null,
    });
    // The service still asks Gateway for its organization as the client connects.
    let session = cli.call("wb_thread_create", start).await.expect("a session");
    let log = async |client: &Connection| -> Vec<Value> {
        let args = json!({ "threadId": session["id"], "afterSeq": 0 });
        let events = client.call("wb_thread_events", args).await.expect("log");
        events.as_array().cloned().unwrap_or_default()
    };
    let of = |events: Vec<Value>, kind: &str| events.into_iter().find(|event| event["event"]["kind"] == kind);
    let asked = eventually("the agent's question", Duration::from_secs(20), async || {
        of(log(&cli).await, "approval")
    })
    .await;
    cli.close();

    // It started on the saved sign-in, with the servers from Settings.
    assert_eq!(gateway.session_opens(), [format!("Bearer {SAVED_TOKEN}")]);
    let launch = std::fs::read_to_string(root.join("launch.json")).expect("the launch record");
    assert!(launch.contains("tracker"), "no Settings server in {launch}");

    // The question waits for the next client.
    let cli = plain_client(&local).await;
    let allow = json!({ "threadId": session["id"], "requestId": asked["event"]["requestId"], "decision": "allow",
                        "message": null, "suggestion": null, "answers": null });
    cli.call("wb_approve", allow).await.expect("answer");
    let end = eventually("the turn's end", Duration::from_secs(20), async || {
        of(log(&cli).await, "turnEnd")
    })
    .await;
    assert_eq!(end["event"]["status"], "completed");
    cli.close();
}

/// Every file under `folder` that holds `text`.
fn files_with(folder: &Path, text: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_with(&path, text));
        } else if path.is_file()
            && std::fs::read(&path).is_ok_and(|bytes| bytes.windows(text.len()).any(|part| part == text.as_bytes()))
        {
            found.push(path);
        }
    }
    found
}

/// The service signs itself in, an older app takes over with its own hello, and the service signs itself in again.
/// What the app saved is the same bytes after each, and no credential is in the service's own folder, its log too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_older_app_and_the_service_take_turns_and_the_saved_sign_in_stays() {
    const OLDER_APPS_TOKEN: &str = "nxc_handed_over_by_an_older_app";
    let root = common::root("closed-turns");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(600));
    let _ends = Ends(local.clone(), root.clone());
    let saved =
        || ["vault.json", "settings.json"].map(|file| std::fs::read(root.join("saved").join(file)).expect("saved"));
    let before = saved();
    let start = async |client: &Connection| {
        let path = json!({ "path": root.join("repo") });
        let project = client.call("wb_project_add", path).await.expect("project");
        let session = json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "hello", "images": [], "worktree": null,
        });
        client.call("wb_thread_create", session).await.expect("a session")["id"].clone()
    };
    // A turn that a stop cuts goes on at the next start, with a sign-in of its own: each turn here ends first.
    let ended = async |client: &Connection, thread: Value| {
        eventually("the end of the turn", Duration::from_secs(20), async || {
            let args = json!({ "threadId": thread, "afterSeq": 0 });
            let events = client.call("wb_thread_events", args).await.expect("the log");
            let ends = |event: &Value| event["event"]["kind"] == "turnEnd";
            events.as_array().is_some_and(|all| all.iter().any(ends)).then_some(())
        })
        .await
    };
    let last_open = async |count: usize| {
        eventually("the session's sign-in", Duration::from_secs(20), async || {
            let opens = gateway.session_opens();
            (opens.len() == count).then(|| opens.last().cloned()).flatten()
        })
        .await
    };

    local.start().await.expect("the service starts");
    let cli = plain_client(&local).await;
    let thread = start(&cli).await;
    assert_eq!(last_open(1).await, format!("Bearer {SAVED_TOKEN}"));
    ended(&cli, thread).await;
    cli.close();
    assert_eq!(saved(), before);

    // An older app's hello has these three fields alone.
    let sign_in = json!({
        "gateway": gateway.url, "token": OLDER_APPS_TOKEN, "scope": format!("{}|acme", gateway.url),
    });
    let app = connect(&local, Some(&sign_in)).await;
    let thread = start(&app).await;
    assert_eq!(last_open(2).await, format!("Bearer {OLDER_APPS_TOKEN}"));
    ended(&app, thread).await;
    app.close();
    assert_eq!(local.stop().await, Ok(true));
    assert_eq!(saved(), before);

    local.start().await.expect("the service starts again");
    let cli = plain_client(&local).await;
    let thread = start(&cli).await;
    assert_eq!(last_open(3).await, format!("Bearer {SAVED_TOKEN}"));
    ended(&cli, thread).await;
    cli.close();
    assert_eq!(local.stop().await, Ok(true));
    assert_eq!(saved(), before);
    for token in [SAVED_TOKEN, OLDER_APPS_TOKEN] {
        assert_eq!(files_with(&local.data, token), Vec::<PathBuf>::new());
    }
}

/// The service knows whose sign-in it holds from the last time Nexus said so. A client gets the person's sessions at
/// once, with Nexus silent, and loses them when Nexus answers that the sign-in is no longer good.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_signed_in_person_sees_their_sessions_while_nexus_is_away() {
    let root = common::root("closed-away");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(600));
    let _ends = Ends(local.clone(), root.clone());
    let sessions = async |client: &Connection| -> Vec<Value> {
        let listed = client.call("wb_threads", json!({})).await.expect("the sessions");
        let ids = listed.as_array().into_iter().flatten().map(|row| row["id"].clone());
        ids.collect()
    };

    local.start().await.expect("the service starts");
    let cli = plain_client(&local).await;
    let path = json!({ "path": root.join("repo") });
    let project = cli.call("wb_project_add", path).await.expect("project");
    let start = json!({
        "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
        "effort": null, "via": "nexus", "text": "hello", "images": [], "worktree": null,
    });
    let session = cli.call("wb_thread_create", start).await.expect("a session")["id"].clone();
    eventually("the end of the turn", Duration::from_secs(20), async || {
        let args = json!({ "threadId": session, "afterSeq": 0 });
        let events = cli.call("wb_thread_events", args).await.expect("the log");
        let ends = |event: &Value| event["event"]["kind"] == "turnEnd";
        events.as_array().is_some_and(|all| all.iter().any(ends)).then_some(())
    })
    .await;
    cli.close();
    assert_eq!(local.stop().await, Ok(true));

    gateway.turns(Mood::Silent);
    local.start().await.expect("the service starts again");
    let asked = std::time::Instant::now();
    let cli = plain_client(&local).await;
    let (shown, waited) = (sessions(&cli).await, asked.elapsed());
    assert_eq!(shown, [session], "after {waited:?}");
    // Without an answer to remember, a client waits 5 seconds for one.
    assert!(waited < Duration::from_secs(3), "{waited:?}");

    gateway.turns(Mood::Refuses);
    eventually("the end of the sign-in", Duration::from_secs(20), async || {
        sessions(&cli).await.is_empty().then_some(())
    })
    .await;
    cli.close();
    // Nothing is remembered of it either.
    assert_eq!(local.stop().await, Ok(true));
    gateway.turns(Mood::Silent);
    local.start().await.expect("the service starts a third time");
    let cli = plain_client(&local).await;
    assert_eq!(sessions(&cli).await, Vec::<Value>::new());
    cli.close();
    assert_eq!(files_with(&local.data, SAVED_TOKEN), Vec::<PathBuf>::new());
}

/// A program of the test's own in the folder the service's `PATH` starts with.
fn program(root: &Path, name: &str, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("bin folder");
    let file = bin.join(name);
    std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).expect("program");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).expect("executable");
}

/// One of the agent's MCP servers, with the socket and the credential its start gave it.
struct Tools {
    address: std::net::SocketAddr,
    token: String,
}

impl Tools {
    /// Starts the server `name` as the agent's launcher does, on the credential the agent got: it starts each server
    /// once and calls no tool.
    async fn start(root: &Path, name: &'static str, address: &str, token: &str) -> Tools {
        let launch = std::fs::read_to_string(root.join("launch.json")).expect("the launch record");
        let env = serde_json::from_str::<Value>(&launch).expect("json")["env"].clone();
        let given = |name: &str| env[name].as_str().unwrap_or_default().to_string();
        let ask = Tools {
            address: given(mcp_servers::APP_ADDRESS_VAR).parse().expect("address"),
            token: given(mcp_servers::APP_TOKEN_VAR),
        };
        let reply = ask.relay(mcp_launch::request(&ask.token, name)).await;
        let server = mcp_launch::answer(&reply).unwrap_or_else(|error| panic!("{name}: {error}"));
        Tools {
            address: server.env[address].parse().expect("address"),
            token: server.env[token].clone(),
        }
    }

    async fn relay(&self, request: Value) -> String {
        let address = self.address;
        nexus_task::spawn_blocking(move || {
            nexus_workbench::app_socket::relay(&address, &request, Duration::from_secs(60)).expect("a reply")
        })
        .await
        .expect("the call")
    }

    /// The reply to one tool's call, and how long it took.
    async fn call(&self, tools: Option<&str>, name: &str, arguments: &Value) -> (String, Duration) {
        let asked = std::time::Instant::now();
        let request = json!({ "token": self.token, "tools": tools, "message": {
            "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments },
        }});
        (self.relay(request).await, asked.elapsed())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agents_tools_work_or_say_why_with_the_desktop_closed() {
    const PULL: &str = "https://github.com/acme/widgets/pull/7";
    let root = common::root("closed-tools");
    let gateway = Gateway::start().await;
    // Far shorter than the test's wait below: the watch alone keeps the service up.
    let local = service(&root, &gateway.url, Duration::from_secs(5));
    let _ends = Ends(local.clone(), root.clone());
    let calls = root.join("gh-calls");
    let pull = json!({
        "number": 7, "title": "Widgets", "url": PULL, "isDraft": false, "state": "OPEN", "statusCheckRollup": [],
        "reviewDecision": "", "latestReviews": [], "mergeable": "MERGEABLE", "comments": [], "headRefName": "widgets",
        "baseRefName": "main",
    });
    program(
        &root,
        "gh",
        &format!("echo \"$*\" >> '{}'\necho '{pull}'", calls.display()),
    );
    program(
        &root,
        "browser",
        &format!(
            "echo \"$*\" > '{}'\necho 'No usable sandbox!' >&2\nexit 1",
            root.join("browser-args").display()
        ),
    );
    let git = |args: &[&str]| {
        let done = nexus_workbench::process::command("git")
            .current_dir(root.join("repo"))
            .args(args)
            .status();
        assert!(done.expect("git").success(), "{args:?}");
    };
    git(&["init", "-q"]);
    git(&["remote", "add", "origin", "https://github.com/acme/widgets.git"]);
    local.start().await.expect("the service starts");

    let cli = plain_client(&local).await;
    let path = json!({ "path": root.join("repo") });
    let project = cli.call("wb_project_add", path).await.expect("project");
    let start = json!({
        "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
        "effort": null, "via": "nexus", "text": "hello", "images": [], "worktree": null,
    });
    let session = cli.call("wb_thread_create", start).await.expect("a session");
    eventually("the turn's end", Duration::from_secs(20), async || {
        let args = json!({ "threadId": session["id"], "afterSeq": 0 });
        let events = cli.call("wb_thread_events", args).await.ok()?;
        events
            .as_array()?
            .iter()
            .any(|event| event["event"]["kind"] == "turnEnd")
            .then_some(())
    })
    .await;

    let nexus = Tools::start(&root, "nexus", mcp_servers::APP_ADDRESS_VAR, mcp_servers::APP_TOKEN_VAR).await;
    let browser = Tools::start(
        &root,
        mcp_servers::BROWSER,
        mcp_servers::BROWSER_ADDRESS_VAR,
        mcp_servers::BROWSER_TOKEN_VAR,
    )
    .await;

    // Only the CLI is connected, then nobody: what needs the app is refused at once.
    let note = json!({ "text": "Widgets are blue." });
    let secret = json!({ "name": "API_KEY", "reason": "to call the API" });
    let refused = async || {
        for (tools, name, arguments) in [
            (mcp_servers::MEMORY_TOOLS, "remember", &note),
            (mcp_servers::SECRET_TOOLS, "request_secret", &secret),
        ] {
            let (reply, took) = nexus.call(Some(tools), name, arguments).await;
            assert!(
                reply.contains("\"isError\":true") && reply.contains("open"),
                "{name}: {reply}"
            );
            assert!(took < Duration::from_secs(5), "{name} waited {took:?} for an app");
        }
    };
    refused().await;
    let (watching, _) = nexus
        .call(
            Some(mcp_servers::PULL_REQUEST_TOOLS),
            "watch_pull_request",
            &json!({ "url": PULL }),
        )
        .await;
    assert!(watching.contains("Watching pull request #7"), "{watching}");
    cli.close();
    refused().await;

    // The browser is the service's own, on an empty profile in its folder. This one cannot start, and says why.
    let (opened, _) = browser
        .call(None, "browser_open", &json!({ "url": "http://127.0.0.1:9/" }))
        .await;
    assert!(opened.contains("sandbox") && opened.contains("open Nexus"), "{opened}");
    let arguments = std::fs::read_to_string(root.join("browser-args")).expect("the browser's arguments");
    assert!(
        arguments.contains(&format!("--user-data-dir={}", local.data.display())),
        "{arguments}"
    );
    assert!(!arguments.contains("no-sandbox"), "{arguments}");

    // The watch is saved beside what a newer app wrote, and only reads.
    let settings = std::fs::read_to_string(root.join("saved").join("settings.json")).expect("settings");
    let settings: Value = serde_json::from_str(&settings).expect("json");
    assert_eq!(settings["aNewerSetting"], 1);
    assert_eq!(settings["mcpServers"][0]["name"], "tracker");
    for call in std::fs::read_to_string(&calls).expect("gh calls").lines() {
        assert!(call.starts_with("pr view "), "not a read: {call}");
    }
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(local.running().is_some(), "the service stopped with a watch on");

    let (done, _) = nexus
        .call(
            Some(mcp_servers::PULL_REQUEST_TOOLS),
            "unwatch_pull_request",
            &json!({ "url": PULL }),
        )
        .await;
    assert!(!done.contains("\"isError\":true"), "{done}");
    eventually(
        "the service stops once nothing is watched",
        Duration::from_secs(30),
        async || local.running().is_none().then_some(()),
    )
    .await;
}
