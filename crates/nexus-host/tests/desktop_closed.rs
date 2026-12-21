//! The background service with no desktop app: nothing here is an app, and nothing hands the service a sign-in. It is
//! a process of its own, started as at login or by the CLI, and reads what the app saved ([`SavedByApp`]).
//!
//! - A schedule that is on keeps it up, and its run starts, works and ends.
//! - A client that says nothing of a sign-in, as the CLI does, starts a session on the saved sign-in, with the MCP
//!   servers from Settings, and answers its question.
//! - The service and an older app take turns, and what the app saved stays as it was.
//!
//! Its agents are the stand-in `claude`, and Gateway a stand-in on a loopback port. No network.

// The service's socket and signals are Unix only.
#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_host::own_account::{Org, Saved, Source};
use nexus_host::server::SignInBody;
use nexus_remote::client::{self, Connection};
use nexus_remote::local::LocalService;
use nexus_workbench::event::{PermissionMode, SessionAgent, TurnStatus, Via, WbEvent};
use nexus_workbench::schedules::{RunStatus, Schedule, When};
use nexus_workbench::store::Store;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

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
    nexus_host::local::set_own_account(Arc::new(SavedByApp {
        gateway,
        folder: folder.into(),
    }));
    nexus_host::lifetime::set_keep_running(Arc::new(|| true));
    let flags: Vec<String> = flags.split_whitespace().map(String::from).collect();
    std::process::exit(nexus_host::local::main(&flags));
}

fn service(root: &Path, gateway: &str, idle_exit: Duration) -> LocalService {
    for folder in ["home", "memory", "repo", "saved"] {
        std::fs::create_dir_all(root.join(folder)).expect("fixture folder");
    }
    // A newer app wrote the settings: the service does not know one of them.
    let vault = json!({ gateway: SAVED_TOKEN, "https://other.test": "nxc_another" });
    let settings =
        json!({ "mcpServers": [{ "name": "tracker", "url": "https://tracker.test/mcp" }], "aNewerSetting": 1 });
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
}

impl Gateway {
    async fn start() -> Gateway {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("port");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        nexus_task::spawn({
            let seen = seen.clone();
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    nexus_task::spawn(answer(stream, seen.clone()));
                }
            }
        });
        Gateway { url, seen }
    }

    fn session_opens(&self) -> Vec<String> {
        let seen = self.seen.lock().expect("requests");
        seen.iter()
            .filter(|(line, _)| line.starts_with("POST /v1/agents/sessions "))
            .map(|(_, authorization)| authorization.clone())
            .collect()
    }
}

async fn answer(mut stream: tokio::net::TcpStream, seen: Arc<Mutex<Vec<(String, String)>>>) {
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
    let (status, body) = if line.starts_with("GET /v1/tenants/me ") {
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
        let schedule = store.schedules(&scope).ok()?.pop()?;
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
        client.call("wb_thread_create", session).await.expect("a session");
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
    start(&cli).await;
    assert_eq!(last_open(1).await, format!("Bearer {SAVED_TOKEN}"));
    cli.close();
    assert_eq!(saved(), before);

    // An older app's hello has these three fields alone.
    let sign_in = json!({
        "gateway": gateway.url, "token": OLDER_APPS_TOKEN, "scope": format!("{}|acme", gateway.url),
    });
    let app = connect(&local, Some(&sign_in)).await;
    start(&app).await;
    assert_eq!(last_open(2).await, format!("Bearer {OLDER_APPS_TOKEN}"));
    app.close();
    assert_eq!(local.stop().await, Ok(true));
    assert_eq!(saved(), before);

    local.start().await.expect("the service starts again");
    let cli = plain_client(&local).await;
    start(&cli).await;
    assert_eq!(last_open(3).await, format!("Bearer {SAVED_TOKEN}"));
    cli.close();
    assert_eq!(local.stop().await, Ok(true));
    assert_eq!(saved(), before);
    for token in [SAVED_TOKEN, OLDER_APPS_TOKEN] {
        assert_eq!(files_with(&local.data, token), Vec::<PathBuf>::new());
    }
}
