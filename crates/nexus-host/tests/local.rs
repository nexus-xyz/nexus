//! The desktop app's own background service, started as a child process the way the app starts it
//! (nexus-remote's `LocalService`, here with `nexus-host local`), its agents the stand-in `claude`, and Gateway a
//! stand-in on a loopback port. No network.
//!
//! - A turn outlives the app: the app's relay goes away mid-turn, the service finishes the turn alone, and a new relay
//!   (the app launched again) reattaches to the same service and reads the whole log, each event once, in order.
//! - Agents start on the app's Gateway sign-in, handed over in the hello.
//! - Stopping the service ends its agents and their children: nothing is left running.
//! - The socket is private, a wrong token is refused, and a server's host refuses the app's sign-in.
//! - The service says where a session's folder is, for the app's "Open in".
//! - An idle service of another version is replaced, and a service with no app stops by itself, once its turn, its
//!   queued message and its waiting question are done.
//! - Its agents get the built-in Nexus server, and their calls of the app's tools reach the app and come back.
//! - The person's sandbox settings apply: agents that need the agent sandbox are refused with the reason, and agy starts
//!   in its own sandbox when its switch is on.
//! - Given the app's device key, it syncs as the app's computer; without one, it syncs nothing.

// nexus-remote's `LocalService` and the service's socket and signals are Unix only.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_remote::client::{self, HelloError, Pushed};
use nexus_remote::local::LocalService;
use nexus_remote::machine::{Backoff, Remote, Sink, Status};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

const APP_TOKEN: &str = "nxc_the_apps_own_token";

/// Gateway's stand-in: every call answered with the same small JSON, except the agent session token route, which
/// it does not have, and the agent's tools key and the agent links, which it makes; what was asked, with its
/// `Authorization`, kept.
struct Gateway {
    url: String,
    /// Says whose a sign-in is while this has a permit.
    names: Arc<tokio::sync::Semaphore>,
    seen: Arc<Mutex<Vec<(String, String)>>>,
}

impl Gateway {
    async fn start() -> Gateway {
        Self::answering(200).await
    }

    /// A Gateway that answers a request for a tools key with `tools_key`, the HTTP status.
    async fn answering(tools_key: u16) -> Gateway {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let url = format!("http://{}", listener.local_addr().unwrap_or_else(|e| panic!("{e}")));
        let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let names = Arc::new(tokio::sync::Semaphore::new(1));
        nexus_task::spawn({
            let (seen, names) = (seen.clone(), names.clone());
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    nexus_task::spawn(answer(stream, seen.clone(), names.clone(), tools_key));
                }
            }
        });
        Gateway { url, names, seen }
    }

    /// The `Authorization` of each `POST /v1/agents/sessions`, the call that opens an agent's Nexus session.
    fn session_opens(&self) -> Vec<String> {
        self.calls("POST /v1/agents/sessions ")
    }

    /// The `Authorization` of each call whose request line starts with `start`.
    fn calls(&self, start: &str) -> Vec<String> {
        self.seen
            .lock()
            .map(|seen| {
                seen.iter()
                    .filter(|(line, _)| line.starts_with(start))
                    .map(|(_, auth)| auth.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
}

async fn answer(
    mut stream: tokio::net::TcpStream,
    seen: Arc<Mutex<Vec<(String, String)>>>,
    names: Arc<tokio::sync::Semaphore>,
    tools_status: u16,
) {
    let mut request = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let Ok(read) = stream.read(&mut chunk).await else {
            return;
        };
        if read == 0 {
            return;
        }
        request.extend_from_slice(&chunk[..read]);
        if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let head = String::from_utf8_lossy(&request[..head_end]).to_string();
    let header = |name: &str| {
        head.lines()
            .find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.trim().eq_ignore_ascii_case(name).then(|| value.trim().to_string())
            })
            .unwrap_or_default()
    };
    let length: usize = header("content-length").parse().unwrap_or(0);
    while request.len() < head_end + length {
        let Ok(read) = stream.read(&mut chunk).await else {
            return;
        };
        if read == 0 {
            break;
        }
        request.extend_from_slice(&chunk[..read]);
    }
    let line = head.lines().next().unwrap_or_default().to_string();
    // A Gateway with agent session keys off: the token route is not there.
    let minting = line.starts_with("POST /v1/agents/sessions/") && line.contains("/token ");
    let (tools_key, agent_link) = (
        line.starts_with("POST /v1/agents/tools-token "),
        line.starts_with("POST /v1/agent-links "),
    );
    let settings = line.starts_with("GET /v1/orgs/settings ");
    if line.starts_with("GET /v1/auth/whoami ") {
        drop(names.acquire().await);
    }
    if let Ok(mut seen) = seen.lock() {
        seen.push((line, header("authorization")));
    }
    let refused = format!("{tools_status} X");
    let (status, body) = if tools_key && tools_status != 200 {
        (refused.as_str(), r#"{"error":{"message":"no"}}"#)
    } else if settings {
        ("200 OK", r#"{"agentSubscriptions":true}"#)
    } else if minting {
        (
            "404 Not Found",
            r#"{"error":{"message":"no such endpoint","code":"not_found"}}"#,
        )
    } else if tools_key {
        (
            "200 OK",
            r#"{"token":"nxa_tools","expiresAt":"2099-01-01T00:00:00Z","tools":true}"#,
        )
    } else if agent_link {
        ("200 OK", r#"{"id":"agl_1","token":"nxo_link"}"#)
    } else {
        ("200 OK", r#"{"id":"ns_local","data":[]}"#)
    };
    let response = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// The app's service in `root`, on `gateway`, signed in as the app is.
fn service(root: &Path, gateway: &str, idle_exit: Duration, version: Option<&str>) -> LocalService {
    let scope = format!("{gateway}|acme");
    let sign_in = json!({ "gateway": gateway, "token": APP_TOKEN, "scope": scope });
    let memory = root.join("memory");
    let _ = std::fs::create_dir_all(&memory);
    let _ = std::fs::create_dir_all(root.join("home"));
    LocalService {
        program: PathBuf::from(env!("CARGO_BIN_EXE_nexus-host")),
        command: vec!["local".into()],
        data: root.join("data"),
        protected_credentials: None,
        // Short: a Unix socket's path has a length limit.
        socket: root.join("run").join("s.sock"),
        worktrees: Some(root.join("wt")),
        reviews: Some(root.join("rv")),
        idle_exit,
        app_program: None,
        env: vec![
            ("HOME".into(), root.join("home").to_string_lossy().into_owned()),
            // No login shell to ask for `PATH`: the child never starts the developer's shell (as `nexus-remote`'s probe tests).
            ("SHELL".into(), String::new()),
            // The service asks each agent for its plan: never one of the developer's.
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("NEXUS_CLAUDE_BIN".into(), env!("CARGO_BIN_EXE_fake-claude").into()),
            ("FAKE_CLAUDE_DIR".into(), memory.to_string_lossy().into_owned()),
            ("FAKE_CLAUDE_SLOW_MS".into(), "2500".into()),
        ],
        version: version.map(String::from),
        sign_in: Arc::new(move || Some(sign_in.clone())),
    }
}

/// Stops the service when the test ends, passed or not. A test that failed first says what the service was at.
struct StopService(LocalService);

impl StopService {
    fn says_what_it_was_at(&self) {
        let pid = self.0.running();
        let log = std::fs::read_to_string(self.0.log()).unwrap_or_else(|error| error.to_string());
        eprintln!("the service: {pid:?}, socket: {}, log:\n{log}", self.0.socket.exists());
        // Where each of its threads waits (Linux).
        let threads = pid.and_then(|pid| std::fs::read_dir(format!("/proc/{pid}/task")).ok());
        for thread in threads.into_iter().flatten().flatten() {
            let read = |name: &str| std::fs::read_to_string(thread.path().join(name)).unwrap_or_default();
            eprintln!("{} waits in {:?}", read("comm").trim(), read("wchan").trim());
        }
    }
}

impl Drop for StopService {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.says_what_it_was_at();
        }
        if let Some(pid) = self.0.running() {
            let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), nix::sys::signal::Signal::SIGTERM);
            for _ in 0..300 {
                if self.0.running().is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Whether `pid` is a live process (a zombie waiting to be reaped is not).
fn alive(pid: i32) -> bool {
    if nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_err() {
        return false;
    }
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => !stat
            .rsplit_once(')')
            .is_some_and(|(_, rest)| rest.trim_start().starts_with('Z')),
        Err(_) => true,
    }
}

enum Heard {
    Push(Pushed),
    Status(Status),
}

struct Channel(mpsc::UnboundedSender<Heard>);

impl Sink for Channel {
    fn retire_draft(&self, _thread: &str, _target: nexus_workbench::draft_boundary::DraftTarget<'_>) {}

    fn push(&self, push: &Pushed) {
        let _ = self.0.send(Heard::Push(push.clone()));
    }
    fn status(&self, status: &Status) {
        let _ = self.0.send(Heard::Status(status.clone()));
    }
}

fn fast() -> Backoff {
    Backoff {
        first: Duration::from_millis(50),
        max: Duration::from_millis(200),
        healthy: Duration::from_secs(60),
    }
}

/// The webview's copy of one session, as in tests/remote.rs.
#[derive(Default)]
struct View {
    thread: String,
    events: BTreeMap<i64, Value>,
    duplicates: Vec<i64>,
    statuses: Vec<Status>,
}

impl View {
    fn last(&self) -> i64 {
        self.events.keys().next_back().copied().unwrap_or(0)
    }

    fn add(&mut self, event: &Value) {
        let seq = event["seq"].as_i64().unwrap_or_default();
        if self.events.insert(seq, event.clone()).is_some() {
            self.duplicates.push(seq);
        }
    }

    fn heard(&mut self, heard: Heard) {
        match heard {
            Heard::Status(status) => self.statuses.push(status),
            Heard::Push(push) => {
                if push.event == "wb:event"
                    && push.payload["threadId"] == json!(self.thread)
                    && push.payload["seq"].as_i64().unwrap_or_default() > self.last()
                {
                    self.add(&push.payload);
                }
            }
        }
    }

    fn kinds(&self) -> Vec<&str> {
        self.events
            .values()
            .filter_map(|e| e["event"]["kind"].as_str())
            .collect()
    }

    fn turn_ends(&self) -> usize {
        self.kinds().iter().filter(|k| **k == "turnEnd").count()
    }

    fn connected(&self) -> usize {
        self.statuses
            .iter()
            .filter(|s| matches!(s, Status::Connected { .. }))
            .count()
    }
}

async fn until(heard: &mut mpsc::UnboundedReceiver<Heard>, view: &mut View, done: impl Fn(&View) -> bool) {
    let waited = tokio::time::timeout(Duration::from_secs(20), async {
        while !done(view) {
            let next = heard.recv().await.unwrap_or_else(|| panic!("the sink closed"));
            view.heard(next);
        }
    })
    .await;
    assert!(
        waited.is_ok(),
        "timed out; have {:?}, statuses {:?}",
        view.kinds(),
        view.statuses
    );
}

async fn call(remote: &Remote, name: &str, args: Value) -> Value {
    remote.call(name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[tokio::test]
async fn a_service_process_cannot_open_another_builds_session_store() {
    let root = common::root("svc-owner");
    let data = root.join("data");
    let owner = nexus_workbench::owner::StoreOwner::take(&data).expect("desktop owns its store");
    let output = tokio::time::timeout(
        Duration::from_secs(5),
        nexus_workbench::process::async_command(env!("CARGO_BIN_EXE_nexus-host"))
            .env("SHELL", "")
            .args(["local", "--data"])
            .arg(&data)
            .arg("--socket")
            .arg(root.join("service.sock"))
            .kill_on_drop(true)
            .output(),
    )
    .await
    .expect("second process exits promptly")
    .expect("run service");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Another Nexus app or background service owns"));
    assert!(
        !data.join("workbench.sqlite3").exists(),
        "refused before opening the database"
    );
    drop(owner);
    let replacement = nexus_workbench::owner::StoreOwner::take(&data).expect("failed child releases all locks");
    drop(replacement);
    std::fs::remove_dir_all(root).expect("remove fixture");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_outlives_the_app_and_the_service_leaves_nothing_behind() {
    let root = common::root("svc");
    let repo = root.join("repo");
    let _ = std::fs::create_dir_all(&repo);
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(600), None);
    let _stop = StopService(local.clone());

    // The app launches: it starts the service and connects.
    let (tx, mut heard) = mpsc::unbounded_channel();
    let app = Remote::start(Arc::new(local.clone()), Arc::new(Channel(tx)), fast());
    let mut view = View::default();
    until(&mut heard, &mut view, |v| v.connected() == 1).await;
    let pid = local.running().unwrap_or_else(|| panic!("no service runs"));

    let project = call(&app, "wb_project_add", json!({ "path": repo })).await;
    let created = call(
        &app,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "slow keepchild", "images": [], "worktree": null,
        }),
    )
    .await;
    view.thread = created["id"].as_str().unwrap_or_default().to_string();
    let thread = view.thread.clone();
    // The app's "Open in" finds the session's folder on this computer.
    let folder = call(&app, "host_folder", json!({ "threadId": thread })).await;
    assert_eq!(folder, project["path"]);
    let snapshot = call(&app, "wb_thread_events", json!({ "threadId": thread, "afterSeq": 0 })).await;
    for event in snapshot.as_array().into_iter().flatten() {
        view.add(event);
    }
    until(&mut heard, &mut view, |v| v.kinds().contains(&"text")).await;
    assert_eq!(view.turn_ends(), 0, "the turn ended before the app quit");

    // The app quits mid-turn: its connection goes, the service and the turn go on.
    app.close();
    drop(heard);
    let before_quit = view.events.clone();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(local.running(), Some(pid));

    // The app launches again: a new relay and an empty webview reattach to the same service.
    let (tx, mut heard) = mpsc::unbounded_channel();
    let app = Remote::start(Arc::new(local.clone()), Arc::new(Channel(tx)), fast());
    let mut again = View {
        thread: thread.clone(),
        ..View::default()
    };
    until(&mut heard, &mut again, |v| v.connected() == 1).await;
    assert_eq!(
        local.running(),
        Some(pid),
        "the service was started over, not reattached"
    );
    let snapshot = call(&app, "wb_thread_events", json!({ "threadId": thread, "afterSeq": 0 })).await;
    for event in snapshot.as_array().into_iter().flatten() {
        again.add(event);
    }
    until(&mut heard, &mut again, |v| v.turn_ends() == 1).await;

    // Nothing lost or shown twice: what the first launch saw is the start of the log, and the log is gapless.
    assert!(again.duplicates.is_empty(), "duplicates: {:?}", again.duplicates);
    for (seq, event) in &before_quit {
        assert_eq!(again.events.get(seq), Some(event), "event {seq} changed");
    }
    let seqs: Vec<i64> = again.events.keys().copied().collect();
    assert!(seqs.windows(2).all(|w| w[1] == w[0] + 1), "{seqs:?}");
    let whole = call(&app, "wb_thread_events", json!({ "threadId": thread, "afterSeq": 0 })).await;
    let whole: BTreeMap<i64, Value> = whole
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e["seq"].as_i64() <= Some(again.last()))
        .map(|e| (e["seq"].as_i64().unwrap_or_default(), e))
        .collect();
    assert_eq!(again.events, whole);

    // The agent started on the app's own Gateway sign-in.
    assert_eq!(gateway.session_opens(), vec![format!("Bearer {APP_TOKEN}")]);
    // It asked once whose the sign-in is, for the app's own token: a stopped session stays that person's after they
    // sign in again.
    assert_eq!(
        gateway.calls("GET /v1/auth/whoami"),
        vec![format!("Bearer {APP_TOKEN}")]
    );

    // Stopping the service (the switch turned off, or a sign-out) ends the agent and what it started.
    let pids = std::fs::read_to_string(repo.join("keepchild.pids")).unwrap_or_default();
    let pids: Vec<i32> = pids.split_whitespace().filter_map(|p| p.parse().ok()).collect();
    assert_eq!(pids.len(), 2, "the agent did not start its child");
    assert!(pids.iter().all(|pid| alive(*pid)), "{pids:?} should run until the stop");
    app.close();
    assert_eq!(local.stop().await, Ok(true));
    assert_eq!(local.running(), None);
    let gone = tokio::time::timeout(Duration::from_secs(10), async {
        while pids.iter().any(|pid| alive(*pid)) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(gone.is_ok(), "left running: {pids:?}");
    // `stop` returns once the service lets go of its lock, the last thing `serve_as` does; the process then drops its
    // runtime and exits. Wait for that exit, within a deadline, rather than read it in the same instant.
    let exited = tokio::time::timeout(Duration::from_secs(10), async {
        while alive(pid) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(exited.is_ok(), "the service {pid} is still running after its stop");
    assert!(!local.socket.exists());
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
}

/// Waits up to `within` for every pid in `pids` to end.
async fn all_end(pids: &[i32], within: Duration) -> bool {
    tokio::time::timeout(within, async {
        while pids.iter().any(|pid| alive(*pid)) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .is_ok()
}

/// A service killed with SIGKILL runs no stop. Its agent gets SIGTERM from Linux as its parent dies
/// (`PR_SET_PDEATHSIG`). A process the agent started in a session of its own (as OpenCode starts an MCP server)
/// survives that, and the next service ends it as it starts: its run's mark names an owner that no longer runs.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_a_killed_service_left_running_ends_when_the_next_one_starts() {
    let root = common::root("svc-kill");
    let repo = root.join("repo");
    let _ = std::fs::create_dir_all(&repo);
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(600), None);
    let _stop = StopService(local.clone());

    let (tx, mut heard) = mpsc::unbounded_channel();
    let app = Remote::start(Arc::new(local.clone()), Arc::new(Channel(tx)), fast());
    let mut view = View::default();
    until(&mut heard, &mut view, |v| v.connected() == 1).await;
    let pid = local.running().unwrap_or_else(|| panic!("no service runs"));
    let project = call(&app, "wb_project_add", json!({ "path": repo })).await;
    call(
        &app,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "slow keepchild session", "images": [], "worktree": null,
        }),
    )
    .await;
    let pids = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let pids = std::fs::read_to_string(repo.join("keepchild.pids")).unwrap_or_default();
            let pids: Vec<i32> = pids.split_whitespace().filter_map(|p| p.parse().ok()).collect();
            if pids.len() == 2 {
                return pids;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the agent did not start its child"));
    let (agent, child) = (pids[0], pids[1]);
    assert!(alive(agent) && alive(child), "{pids:?} should run");

    // The service is killed: no stop runs. The app's relay loses it.
    app.close();
    drop(heard);
    let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), nix::sys::signal::Signal::SIGKILL);
    assert!(
        all_end(&[pid], Duration::from_secs(10)).await,
        "the service {pid} outlived SIGKILL"
    );
    assert!(
        all_end(&[agent], Duration::from_secs(10)).await,
        "the agent {agent} outlived its killed service"
    );
    // The child, in a session of its own, still runs here. That is not asserted: a service that another test starts
    // meanwhile sweeps the whole machine and may end it first.

    // The app launches again and starts a new service, which ends what the killed one left.
    let (tx, mut heard) = mpsc::unbounded_channel();
    let app = Remote::start(Arc::new(local.clone()), Arc::new(Channel(tx)), fast());
    let mut again = View::default();
    until(&mut heard, &mut again, |v| v.connected() == 1).await;
    assert_ne!(local.running(), Some(pid));
    let swept = all_end(&[child], Duration::from_secs(10)).await;
    if !swept {
        let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(child), nix::sys::signal::Signal::SIGKILL);
    }
    assert!(swept, "the next service left {child} running");
    app.close();
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_this_person_with_the_token_gets_in() {
    use nexus_remote::machine::Link as _;
    use std::os::unix::fs::PermissionsExt as _;
    let root = common::root("svc-lock");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(600), None);
    let _stop = StopService(local.clone());
    local.start().await.unwrap_or_else(|e| panic!("{e}"));

    let mode = |path: &Path| {
        std::fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o777)
            .unwrap_or(0)
    };
    assert_eq!(mode(&local.socket), 0o600);
    assert_eq!(mode(local.socket.parent().unwrap_or(&root)), 0o700);
    assert_eq!(mode(&local.data.join("token")), 0o600);

    let stream = tokio::net::UnixStream::connect(&local.socket)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let refused = client::open(Box::new(stream), "not-the-token-not-the-token-not-the-token", None).await;
    assert!(
        matches!(&refused, Err(HelloError::Failed(error)) if error == "Wrong token."),
        "{:?}",
        refused.err()
    );

    // A server's host never takes the app's sign-in: it has its own device token.
    let server = common::start("svc-srv");
    let stream = tokio::net::UnixStream::connect(&server.socket)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let sign_in = json!({ "gateway": gateway.url, "token": APP_TOKEN, "scope": "gw|org" });
    let refused = client::open(Box::new(stream), common::TOKEN, Some(&sign_in)).await;
    assert!(
        matches!(&refused, Err(HelloError::Failed(error)) if error.contains("nexus-host login")),
        "{:?}",
        refused.err()
    );
    let _ = server.stop.send(true);
    let _ = std::fs::remove_dir_all(&server.root);

    let home = tempfile::Builder::new()
        .prefix("nx")
        .tempdir_in("/tmp")
        .expect("short home");
    let mut blocked = local.clone();
    blocked.protected_credentials = Some(nexus_remote::local::ProtectedCredentials {
        paths: nexus_workbench::desktop_service::ProtectedPaths::new(home.path(), &local.data)
            .expect("protected paths"),
        wanted: true,
    });
    assert_eq!(
        blocked.open().await.err().as_deref(),
        Some(nexus_remote::local::LEGACY_SERVICE)
    );
    assert!(
        local.running().is_some(),
        "the protected window leaves the legacy service running"
    );
    // Desktop's explicit quit hand-off calls this even when its service connection is unavailable.
    assert_eq!(blocked.stop().await, Ok(true));
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_idle_older_service_is_replaced_and_one_with_no_app_stops_by_itself() {
    let root = common::root("svc-idle");
    let gateway = Gateway::start().await;
    // The app is another version than the running service: a service it finds idle is started over with its own.
    let local = service(&root, &gateway.url, Duration::from_secs(2), Some("0.0.0-the-app"));
    let _stop = StopService(local.clone());
    local.start().await.unwrap_or_else(|e| panic!("{e}"));
    let first = local.running().unwrap_or_else(|| panic!("no service runs"));

    let (tx, mut heard) = mpsc::unbounded_channel();
    let app = Remote::start(Arc::new(local.clone()), Arc::new(Channel(tx)), fast());
    let mut view = View::default();
    until(&mut heard, &mut view, |v| v.connected() == 1).await;
    assert!(view.statuses.contains(&Status::Updating), "{:?}", view.statuses);
    let second = local
        .running()
        .unwrap_or_else(|| panic!("no service runs after the update"));
    assert_ne!(second, first);
    // Once: the build here is still not the app's version, and it is kept rather than replaced in a loop.
    assert!(
        matches!(app.status(), Status::Connected { update: Some(ref v), .. } if v == "0.0.0-the-app"),
        "{:?}",
        app.status()
    );

    // The app goes, and nothing is busy: the service stops by itself.
    app.close();
    let stopped = tokio::time::timeout(Duration::from_secs(15), async {
        while local.running().is_some() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    assert!(stopped.is_ok(), "the idle service kept running");
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
}

/// The app, connected to its service.
async fn connected(local: &LocalService) -> (Remote, mpsc::UnboundedReceiver<Heard>, View) {
    let (tx, mut heard) = mpsc::unbounded_channel();
    let app = Remote::start(Arc::new(local.clone()), Arc::new(Channel(tx)), fast());
    let mut view = View::default();
    until(&mut heard, &mut view, |v| v.connected() == 1).await;
    (app, heard, view)
}

/// Starts a session with `text` and reads its log up to the first event of `kind`.
async fn started(
    root: &Path,
    app: &Remote,
    heard: &mut mpsc::UnboundedReceiver<Heard>,
    view: &mut View,
    text: &str,
    kind: &str,
) {
    let repo = root.join("repo");
    let _ = std::fs::create_dir_all(&repo);
    let project = call(app, "wb_project_add", json!({ "path": repo })).await;
    let created = call(
        app,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": text, "images": [], "worktree": null,
        }),
    )
    .await;
    view.thread = created["id"].as_str().unwrap_or_default().to_string();
    read_log(app, view).await;
    until(heard, view, |v| v.kinds().contains(&kind)).await;
}

/// The session's log so far.
async fn read_log(app: &Remote, view: &mut View) {
    let args = json!({ "threadId": view.thread, "afterSeq": view.last() });
    for event in call(app, "wb_thread_events", args)
        .await
        .as_array()
        .into_iter()
        .flatten()
    {
        view.add(event);
    }
}

/// How each turn of the session ended.
fn ends(view: &View) -> Vec<&str> {
    view.events
        .values()
        .filter(|e| e["event"]["kind"] == "turnEnd")
        .filter_map(|e| e["event"]["status"].as_str())
        .collect()
}

/// Waits for the service to stop by itself.
async fn stops_alone(local: &LocalService) {
    let stopped = tokio::time::timeout(Duration::from_secs(30), async {
        while local.running().is_some() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(stopped.is_ok(), "the idle service kept running");
}

/// The app quits for good, with the service's idle time much shorter than the work: a running turn and the message
/// queued behind it both finish before the service stops by itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_service_with_no_app_finishes_its_turn_and_the_queued_message_before_it_stops() {
    let root = common::root("svc-queue");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_millis(1500), None);
    let _stop = StopService(local.clone());
    let (app, mut heard, mut view) = connected(&local).await;
    started(&root, &app, &mut heard, &mut view, "slow work", "text").await;
    call(
        &app,
        "wb_send",
        json!({ "threadId": view.thread, "text": "slow again", "images": [], "queued": true }),
    )
    .await;
    assert_eq!(view.turn_ends(), 0, "the turn ended before the app quit");
    app.close();

    stops_alone(&local).await;

    // The next launch finds both turns done, none cut by the stop.
    let (app, _heard, mut after) = connected(&local).await;
    after.thread = view.thread.clone();
    read_log(&app, &mut after).await;
    assert_eq!(ends(&after), ["completed", "completed"], "{:?}", after.kinds());
    app.close();
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
}

/// The computer restarts in the middle of a turn: the service stops with a message queued. It starts again with no
/// sign-in, and the cut turn and then the message go on once the app hands one over. An app that connects again later
/// starts nothing twice.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_the_services_stop_cut_goes_on_when_the_app_is_back() {
    let root = common::root("svc-resume");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_secs(600), None);
    let _stop = StopService(local.clone());
    let (app, mut heard, mut view) = connected(&local).await;
    started(&root, &app, &mut heard, &mut view, "slow work", "text").await;
    call(
        &app,
        "wb_send",
        json!({ "threadId": view.thread, "text": "slow again", "images": [], "queued": true }),
    )
    .await;
    assert_eq!(view.turn_ends(), 0, "the turn ended before the service stopped");
    app.close();
    let pid = local.running().unwrap_or_else(|| panic!("no service runs"));
    let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), nix::sys::signal::Signal::SIGTERM);
    assert!(
        all_end(&[pid], Duration::from_secs(20)).await,
        "the service {pid} kept running"
    );

    let (app, mut heard, mut after) = connected(&local).await;
    after.thread = view.thread.clone();
    read_log(&app, &mut after).await;
    until(&mut heard, &mut after, |v| v.turn_ends() == 3).await;
    assert_eq!(
        ends(&after),
        ["interrupted", "completed", "completed"],
        "{:?}",
        after.kinds()
    );
    app.close();

    let (app, _heard, mut again) = connected(&local).await;
    again.thread = view.thread.clone();
    read_log(&app, &mut again).await;
    assert_eq!(ends(&again).len(), 3, "{:?}", again.kinds());
    app.close();
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
}

/// A question that waits for the person holds the service well past its idle time, and the answer still reaches the
/// agent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_service_with_no_app_keeps_a_waiting_question() {
    let root = common::root("svc-ask");
    let gateway = Gateway::start().await;
    let local = service(&root, &gateway.url, Duration::from_millis(1500), None);
    let _stop = StopService(local.clone());
    let (app, mut heard, mut view) = connected(&local).await;
    started(&root, &app, &mut heard, &mut view, "use a tool", "approval").await;
    let pid = local.running().unwrap_or_else(|| panic!("no service runs"));
    app.close();
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(local.running(), Some(pid), "the service stopped over a question");

    let (app, mut heard, mut again) = connected(&local).await;
    again.thread = view.thread.clone();
    read_log(&app, &mut again).await;
    let asked = again
        .events
        .values()
        .find(|e| e["event"]["kind"] == "approval")
        .cloned()
        .unwrap_or_default();
    call(
        &app,
        "wb_approve",
        json!({ "threadId": again.thread, "requestId": asked["event"]["requestId"], "decision": "allow",
                "message": null, "suggestion": null, "answers": null }),
    )
    .await;
    until(&mut heard, &mut again, |v| v.turn_ends() == 1).await;
    assert_eq!(ends(&again), ["completed"]);

    // Answered: nothing holds it any more.
    app.close();
    stops_alone(&local).await;
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
}

/// Waits up to 20 seconds for the stand-in `claude` to write what it was started with.
async fn launched(record: &Path) -> Value {
    let read = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Ok(text) = std::fs::read_to_string(record) {
                return serde_json::from_str::<Value>(&text).unwrap_or_else(|e| panic!("{e}"));
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    read.unwrap_or_else(|_| panic!("the agent did not start"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn its_agents_reach_the_apps_tools_through_it() {
    use nexus_workbench::app_socket::{self, CALL_EVENT, REPLY_CALL, Relayed};
    use nexus_workbench::mcp_servers::{APP_ADDRESS_VAR, APP_TOKEN_VAR, PULL_REQUEST_TOOLS, REPLY_WAIT, TOKEN_VAR};

    let root = common::root("svc-tools");
    let repo = root.join("repo");
    let _ = std::fs::create_dir_all(&repo);
    let gateway = Gateway::start().await;
    let record = root.join("launch.json");
    let mut local = service(&root, &gateway.url, Duration::from_secs(600), None);
    local.app_program = Some(PathBuf::from("/opt/nexus/nexus-desktop"));
    local
        .env
        .push(("FAKE_LAUNCH_RECORD".into(), record.to_string_lossy().into_owned()));
    local.env.push(("FAKE_RECORD_SECRETS".into(), "1".into()));
    let _stop = StopService(local.clone());

    let (tx, mut heard) = mpsc::unbounded_channel();
    let app = Remote::start(Arc::new(local.clone()), Arc::new(Channel(tx)), fast());
    let mut view = View::default();
    until(&mut heard, &mut view, |v| v.connected() == 1).await;
    let project = call(&app, "wb_project_add", json!({ "path": repo })).await;
    let created = call(
        &app,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "hello", "images": [], "worktree": null,
        }),
    )
    .await;
    let thread = created["id"].as_str().unwrap_or_default().to_string();

    // The agent starts with the built-in server: the app's binary, and the service's socket in its environment only.
    let started = launched(&record).await;
    let config = started["args"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find(|arg| arg.contains("\"nexus\""))
        .and_then(|arg| arg.strip_prefix("--mcp-config="))
        .map(|config| serde_json::from_str::<Value>(config).unwrap_or_else(|e| panic!("{e}")))
        .unwrap_or_else(|| panic!("no built-in server in {:?}", started["args"]));
    assert_eq!(config["mcpServers"]["nexus"]["command"], "/opt/nexus/nexus-desktop");
    assert_eq!(config["mcpServers"]["nexus"]["args"], json!(["--mcp-launch=nexus"]));
    let address: std::net::SocketAddr = started["env"][APP_ADDRESS_VAR]
        .as_str()
        .and_then(|address| address.parse().ok())
        .unwrap_or_else(|| panic!("no app socket in the agent's environment"));
    assert!(address.ip().is_loopback());
    // The agent's variable is the launch credential. The built-in server's tool credential is in the launch answer.
    let launch_token = started["env"][APP_TOKEN_VAR].as_str().unwrap_or_default().to_string();
    assert!(!launch_token.is_empty());
    let launch = json!({"token": launch_token, "tools": app_socket::LAUNCH_TOOLS,
                        "message": {"jsonrpc": "2.0", "id": 1, "method": "launch", "params": {"name": "nexus"}}});
    let launched = nexus_task::spawn_blocking(move || app_socket::relay(&address, &launch, REPLY_WAIT))
        .await
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|e| panic!("{e}"));
    let launched: Value = serde_json::from_str(launched.trim()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(launched["result"]["args"], json!(["--mcp"]), "{launched}");
    let credential = launched["result"]["env"][APP_TOKEN_VAR]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(!credential.is_empty() && credential != launch_token, "{launched}");
    // Gateway offers the agent's tools key: the built-in server runs on it, never on the app's sign-in, and makes its
    // own connector link with it.
    assert_eq!(launched["result"]["env"][TOKEN_VAR], "nxa_tools", "{launched}");
    assert!(
        launched["result"]["env"].get("NEXUS_MCP_APP_LINKS").is_none(),
        "{launched}"
    );
    assert!(!launched.to_string().contains(APP_TOKEN), "{launched}");

    // The built-in server relays a pull request tool's call: the service passes it to the app, and the app's answer
    // comes back.
    let message = json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "watch_pull_request"}});
    let request = json!({"token": credential, "tools": PULL_REQUEST_TOOLS, "message": message});
    let asked = nexus_task::spawn_blocking(move || app_socket::relay(&address, &request, REPLY_WAIT));
    let relayed = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            match heard.recv().await {
                Some(Heard::Push(push)) if push.event == CALL_EVENT => return Relayed::from_payload(&push.payload),
                Some(_) => {}
                None => return None,
            }
        }
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_else(|| panic!("the app was not asked"));
    assert_eq!(relayed.grant.thread, thread);
    assert_eq!(relayed.grant.scope, format!("{}|acme", gateway.url));
    assert_eq!(relayed.input["message"], message);
    let answer = json!({"jsonrpc": "2.0", "id": 9, "result": {"content": [{"type": "text", "text": "watching"}]}});
    call(&app, REPLY_CALL, relayed.reply(answer.clone())).await;
    let reply = asked
        .await
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(serde_json::from_str::<Value>(reply.trim()).ok(), Some(answer));

    // A credential the service did not hand out gets nothing from the app.
    let forged = json!({"token": "forged", "tools": PULL_REQUEST_TOOLS, "message": message});
    let refused = nexus_task::spawn_blocking(move || app_socket::relay(&address, &forged, REPLY_WAIT))
        .await
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(refused.contains("invalid or expired"), "{refused}");

    app.close();
    assert_eq!(local.stop().await, Ok(true));
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
}

/// With Nexus out of reach, an agent on the person's own plan runs, with the tools of this computer and without the
/// app's sign-in. One whose model goes through Nexus stops, with a sentence that names no address.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_nexus_the_own_plan_runs_and_a_model_through_nexus_stops() {
    use nexus_workbench::app_socket;
    use nexus_workbench::mcp_servers::{APP_ADDRESS_VAR, APP_TOKEN_VAR, NEXUS_OFF_VAR, REPLY_WAIT, TOKEN_VAR};

    let root = common::root("svc-offline");
    let repo = root.join("repo");
    let _ = std::fs::create_dir_all(&repo);
    // Bound and not listening: every connection is refused, and no other test gets the port.
    let socket = tokio::net::TcpSocket::new_v4().unwrap_or_else(|e| panic!("{e}"));
    socket
        .bind(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
        .unwrap_or_else(|e| panic!("{e}"));
    let gateway = format!("http://{}", socket.local_addr().unwrap_or_else(|e| panic!("{e}")));
    let record = root.join("launch.json");
    let mut local = service(&root, &gateway, Duration::from_secs(600), None);
    local.app_program = Some(PathBuf::from("/opt/nexus/nexus-desktop"));
    local
        .env
        .push(("FAKE_LAUNCH_RECORD".into(), record.to_string_lossy().into_owned()));
    local.env.push(("FAKE_RECORD_SECRETS".into(), "1".into()));
    // Nexus said before that the organization allows personal plans.
    let _ = std::fs::create_dir_all(&local.data);
    let mut options = nexus_client::ClientOptions::new(&gateway);
    options.api_key = Some(APP_TOKEN.into());
    let client = nexus_client::Client::new(options);
    nexus_workbench::plan_rule::PlanRule::of(&local.data, &format!("{gateway}|acme"), &client).remember(true);
    let _stop = StopService(local.clone());

    let (app, mut heard, mut view) = connected(&local).await;
    let project = call(&app, "wb_project_add", json!({ "path": repo })).await;
    let create = |via: &str| {
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": via, "text": "hello", "images": [], "worktree": null,
        })
    };
    let created = call(&app, "wb_thread_create", create("subscription")).await;
    view.thread = created["id"].as_str().unwrap_or_default().to_string();
    let started = launched(&record).await;
    assert!(
        !started.to_string().contains(APP_TOKEN),
        "the agent holds the app's sign-in"
    );
    let args = started["args"].to_string();
    assert!(args.contains("--mcp-launch=nexus_browser"), "the browser stays: {args}");
    let address: std::net::SocketAddr = started["env"][APP_ADDRESS_VAR]
        .as_str()
        .and_then(|address| address.parse().ok())
        .unwrap_or_else(|| panic!("no app socket in the agent's environment"));
    let launch = json!({"token": started["env"][APP_TOKEN_VAR], "tools": app_socket::LAUNCH_TOOLS,
                        "message": {"jsonrpc": "2.0", "id": 1, "method": "launch", "params": {"name": "nexus"}}});
    let server = nexus_task::spawn_blocking(move || app_socket::relay(&address, &launch, REPLY_WAIT))
        .await
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        !server.contains(APP_TOKEN),
        "the built-in server holds the app's sign-in"
    );
    let server: Value = serde_json::from_str(server.trim()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(server["result"]["env"][NEXUS_OFF_VAR], "1", "{server}");
    assert!(server["result"]["env"].get(TOKEN_VAR).is_none(), "{server}");

    read_log(&app, &mut view).await;
    until(&mut heard, &mut view, |v| v.turn_ends() == 1).await;
    assert_eq!(ends(&view), ["completed"]);
    let log = json!(view.events.values().collect::<Vec<_>>()).to_string();
    let notice = "Nexus can't be reached, so its tools are off for now. Claude Code works.";
    assert_eq!(log.matches(notice).count(), 1, "{log}");

    let created = call(&app, "wb_thread_create", create("nexus")).await;
    let mut view = View {
        thread: created["id"].as_str().unwrap_or_default().to_string(),
        ..View::default()
    };
    read_log(&app, &mut view).await;
    let stopped = |v: &View| {
        json!(v.events.values().collect::<Vec<_>>())
            .to_string()
            .contains("Nexus can't be reached, so Claude Code can't start.")
    };
    until(&mut heard, &mut view, stopped).await;
    let log = json!(view.events.values().collect::<Vec<_>>()).to_string();
    let address = gateway.trim_start_matches("http://");
    assert!(!log.contains(address), "{log}");

    app.close();
    assert_eq!(local.stop().await, Ok(true));
    drop((_stop, socket));
    let _ = std::fs::remove_dir_all(&root);
}

/// What the agent and its built-in Nexus server hold after Gateway answers a request for a tools key with `status`:
/// the agent's launch, the server's environment, and the session's log.
async fn started_after(status: u16) -> (Value, Value, String) {
    use nexus_workbench::app_socket;
    use nexus_workbench::mcp_servers::{APP_ADDRESS_VAR, APP_TOKEN_VAR, REPLY_WAIT};

    let root = common::root(&format!("svc-key-{status}"));
    let repo = root.join("repo");
    let _ = std::fs::create_dir_all(&repo);
    let gateway = Gateway::answering(status).await;
    let record = root.join("launch.json");
    let mut local = service(&root, &gateway.url, Duration::from_secs(600), None);
    local.app_program = Some(PathBuf::from("/opt/nexus/nexus-desktop"));
    local
        .env
        .push(("FAKE_LAUNCH_RECORD".into(), record.to_string_lossy().into_owned()));
    local.env.push(("FAKE_RECORD_SECRETS".into(), "1".into()));
    let _stop = StopService(local.clone());

    let (app, mut heard, mut view) = connected(&local).await;
    let project = call(&app, "wb_project_add", json!({ "path": repo })).await;
    let created = call(
        &app,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "subscription", "text": "hello", "images": [], "worktree": null,
        }),
    )
    .await;
    view.thread = created["id"].as_str().unwrap_or_default().to_string();
    let started = launched(&record).await;
    let address: std::net::SocketAddr = started["env"][APP_ADDRESS_VAR]
        .as_str()
        .and_then(|address| address.parse().ok())
        .unwrap_or_else(|| panic!("no app socket in the agent's environment"));
    let launch = json!({"token": started["env"][APP_TOKEN_VAR], "tools": app_socket::LAUNCH_TOOLS,
                        "message": {"jsonrpc": "2.0", "id": 1, "method": "launch", "params": {"name": "nexus"}}});
    let server = nexus_task::spawn_blocking(move || app_socket::relay(&address, &launch, REPLY_WAIT))
        .await
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|e| panic!("{e}"));
    let server: Value = serde_json::from_str(server.trim()).unwrap_or_else(|e| panic!("{e}"));
    read_log(&app, &mut view).await;
    until(&mut heard, &mut view, |v| v.turn_ends() == 1).await;
    assert_eq!(ends(&view), ["completed"], "{status}");
    let log = json!(view.events.values().collect::<Vec<_>>()).to_string();

    app.close();
    assert_eq!(local.stop().await, Ok(true));
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
    (started, server["result"]["env"].clone(), log)
}

const TOOLS_OFF: &str = "Nexus did not give its tools a key, so they are off for this session. Claude Code works.";

/// Gateway refuses the agent's tools key: the agent runs without the tools that need Nexus. Neither the agent nor its
/// built-in server holds the app's sign-in, and the session says so once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_tools_key_never_becomes_the_sign_in() {
    use nexus_workbench::mcp_servers::{NEXUS_OFF_VAR, TOKEN_VAR};

    let (a, b, c) = tokio::join!(started_after(401), started_after(403), started_after(429));
    for (status, (agent, server, log)) in [(401, a), (403, b), (429, c)] {
        assert!(
            !agent.to_string().contains(APP_TOKEN),
            "{status}: the agent holds the sign-in"
        );
        assert!(
            !server.to_string().contains(APP_TOKEN),
            "{status}: the tools hold the sign-in"
        );
        assert!(server.get(TOKEN_VAR).is_none(), "{status}: {server}");
        assert_eq!(server[NEXUS_OFF_VAR], "1", "{status}: {server}");
        assert_eq!(log.matches(TOOLS_OFF).count(), 1, "{status}: {log}");
    }
}

/// A Gateway that does not have the route yet: the tools work as they did.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gateway_without_tools_keys_keeps_the_nexus_tools() {
    use nexus_workbench::mcp_servers::TOKEN_VAR;

    let (_, server, log) = started_after(404).await;
    assert_eq!(server[TOKEN_VAR], APP_TOKEN, "{server}");
    assert!(!log.contains(TOOLS_OFF), "{log}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn given_the_apps_device_key_it_syncs_as_this_computer() {
    use base64::Engine as _;

    let root = common::root("svc-sync");
    let repo = root.join("repo");
    let _ = std::fs::create_dir_all(&repo);
    let gateway = Gateway::start().await;
    let device = nexus_client::e2e::DeviceKey::generate();
    let key = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&device.secret_bytes()[..]);
    let mut local = service(&root, &gateway.url, Duration::from_secs(600), None);
    let sign_in = json!({
        "gateway": gateway.url, "token": APP_TOKEN, "scope": format!("{}|acme", gateway.url), "deviceKey": key,
    });
    local.sign_in = Arc::new(move || Some(sign_in.clone()));
    let _stop = StopService(local.clone());

    let (tx, mut heard) = mpsc::unbounded_channel();
    let app = Remote::start(Arc::new(local.clone()), Arc::new(Channel(tx)), fast());
    let mut view = View::default();
    until(&mut heard, &mut view, |v| v.connected() == 1).await;
    let project = call(&app, "wb_project_add", json!({ "path": repo })).await;
    call(
        &app,
        "wb_thread_create",
        json!({
            "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "default",
            "effort": null, "via": "nexus", "text": "hello", "images": [], "worktree": null,
        }),
    )
    .await;

    // Its sync connects on the app's sign-in: Gateway is asked who that credential is. The stand-in's answer is not a
    // person, so nothing more is sent.
    let asked = tokio::time::timeout(Duration::from_secs(20), async {
        while gateway.calls("GET /v1/auth/whoami").is_empty() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(asked.is_ok(), "the service never connected its sync");
    assert_eq!(gateway.calls("GET /v1/auth/whoami")[0], format!("Bearer {APP_TOKEN}"));
    // The content keys' store is the app's, in its data folder.
    assert!(local.data.join("session-sync-keys.sqlite3").exists());

    app.close();
    assert_eq!(local.stop().await, Ok(true));
    drop(_stop);
    let _ = std::fs::remove_dir_all(&root);
}

/// The person turned the agent sandbox on, and the app named the folder of its sign-in. The stand-in agent writes there.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_starts_in_the_agent_sandbox_or_not_at_all() {
    let root = common::root("svc-sandbox");
    let gateway = Gateway::start().await;
    let sign_in = root.join("sign-in");
    std::fs::create_dir_all(&sign_in).expect("the app's folder");
    let written = sign_in.join("launch.json");
    let mut local = service(&root, &gateway.url, Duration::from_secs(600), None);
    local
        .command
        .extend(["--close".into(), sign_in.to_string_lossy().into_owned()]);
    local.env.extend([
        ("FAKE_LAUNCH_RECORD".into(), written.to_string_lossy().into_owned()),
        ("NEXUS_DESKTOP_AGENT_SANDBOX".into(), "on".into()),
    ]);
    let _stop = StopService(local.clone());
    let (app, mut heard, mut view) = connected(&local).await;

    started(&root, &app, &mut heard, &mut view, "hello", "turnEnd").await;

    // A Linux computer may have no working bubblewrap. Then the agent does not start.
    if !cfg!(target_os = "linux") || ends(&view) == ["completed"] {
        assert_eq!(ends(&view), ["completed"], "{:?}", view.events);
    } else {
        assert_eq!(refusal(&view), "agent_sandbox_unavailable");
    }
    assert!(!written.exists(), "the agent reached the closed folder");
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}

/// The stand-in Gateway says of the sign-in that it is no person's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_running_session_shows_on_when_gateway_says_whose_the_sign_in_is() {
    let root = common::root("svc-named");
    let gateway = Gateway::start().await;
    let held = gateway.names.acquire().await.expect("the permit");
    let local = service(&root, &gateway.url, Duration::from_secs(600), None);
    let _stop = StopService(local.clone());
    let (app, mut heard, mut view) = connected(&local).await;

    started(&root, &app, &mut heard, &mut view, "slow", "text").await;
    assert_eq!(view.turn_ends(), 0);
    drop(held);
    until(&mut heard, &mut view, |view| view.turn_ends() == 1).await;
    assert_eq!(ends(&view), ["completed"]);
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}

/// The sandbox cannot close a `.nexus` that is not a folder.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_does_not_start_when_its_sandbox_cannot() {
    let root = common::root("svc-no-sandbox");
    let gateway = Gateway::start().await;
    let record = root.join("launch.json");
    let mut local = service(&root, &gateway.url, Duration::from_secs(600), None);
    std::fs::write(root.join("home").join(".nexus"), "").expect("a file");
    local.env.extend([
        ("FAKE_LAUNCH_RECORD".into(), record.to_string_lossy().into_owned()),
        ("NEXUS_DESKTOP_AGENT_SANDBOX".into(), "on".into()),
    ]);
    let _stop = StopService(local.clone());
    let (app, mut heard, mut view) = connected(&local).await;

    started(&root, &app, &mut heard, &mut view, "hello", "turnEnd").await;

    assert_eq!(ends(&view), ["error"]);
    assert_eq!(refusal(&view), "agent_sandbox_unavailable");
    assert!(!record.exists(), "the agent started");
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}

/// The code of the error that ended the turn.
fn refusal(view: &View) -> String {
    let error = view.events.values().map(|e| &e["event"]).find(|e| e["kind"] == "error");
    let error = error.unwrap_or_else(|| panic!("no reason in {:?}", view.events));
    error["code"]
        .as_str()
        .unwrap_or_else(|| panic!("no code: {error}"))
        .to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agy_starts_as_its_sandbox_switch_says() {
    agy_follows_its_switch("svc-agy", false).await;
}

/// The settings that an app names with `--settings` count, and not those of the Nexus app.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agy_starts_as_the_switch_in_the_named_settings_says() {
    agy_follows_its_switch("svc-agy-named", true).await;
}

async fn agy_follows_its_switch(name: &str, named: bool) {
    use std::os::unix::fs::PermissionsExt as _;

    let root = common::root(name);
    let gateway = Gateway::start().await;
    // An `agy` that writes its arguments and ends.
    let agy = root.join("agy");
    let record = root.join("agy-args");
    let script = format!("#!/bin/sh\necho \"$@\" >> '{}'\n", record.display());
    std::fs::write(&agy, script).unwrap_or_else(|e| panic!("{e}"));
    std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o755)).unwrap_or_else(|e| panic!("{e}"));
    let home = root.join("home");
    let config = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        home.join(".config")
    };
    let config = config.join(nexus_desktop_core::settings::APP_IDENTIFIER);
    std::fs::create_dir_all(&config).unwrap_or_else(|e| panic!("{e}"));
    let mut local = service(&root, &gateway.url, Duration::from_secs(600), None);
    local.env.extend([
        ("NEXUS_ANTIGRAVITY_BIN".into(), agy.to_string_lossy().into_owned()),
        (
            "XDG_CONFIG_HOME".into(),
            home.join(".config").to_string_lossy().into_owned(),
        ),
    ]);
    let settings = if named {
        root.join("named").join("settings.json")
    } else {
        config.join("settings.json")
    };
    if named {
        let _ = std::fs::create_dir_all(root.join("named"));
        local
            .command
            .extend(["--settings".into(), settings.to_string_lossy().into_owned()]);
    }
    let _stop = StopService(local.clone());
    let (app, _heard, _view) = connected(&local).await;
    let repo = root.join("repo");
    let _ = std::fs::create_dir_all(&repo);
    let project = call(&app, "wb_project_add", json!({ "path": repo })).await;

    // Read at each start, so the same service follows a change.
    for on in [true, false] {
        let switch = |on: bool| json!({ "antigravitySandbox": on }).to_string();
        if named {
            std::fs::write(config.join("settings.json"), switch(!on)).unwrap_or_else(|e| panic!("{e}"));
        }
        std::fs::write(&settings, switch(on)).unwrap_or_else(|e| panic!("{e}"));
        let _ = std::fs::remove_file(&record);
        call(
            &app,
            "wb_thread_create",
            json!({
                "projectId": project["id"], "agent": "antigravity", "model": null, "permissionMode": "default",
                "effort": null, "via": "subscription", "text": "hello", "images": [], "worktree": null,
            }),
        )
        .await;
        let start = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let seen = std::fs::read_to_string(&record).unwrap_or_default();
                if let Some(line) = seen.lines().find(|line| line.ends_with("acp")) {
                    return line.to_string();
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("agy did not start: {:?}", std::fs::read_to_string(&record)));
        assert_eq!(start.contains("--sandbox"), on, "{start}");
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}

/// Nobody but the service reads the plans: the app only names the settings. The agents take their time to answer, and a
/// session does not wait for them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_starts_before_the_plans_are_read_and_later_ones_leave_a_login_near_its_limit() {
    let engine = EngineWithLogins::start("svc-limit", &json!({}), "a_2").await;
    assert_eq!(engine.session().await, ".claude");
    std::fs::write(engine.root.join("answer"), "").unwrap_or_else(|e| panic!("{e}"));
    let moved = tokio::time::timeout(Duration::from_secs(20), async {
        while engine.session().await != "a_2" {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    moved.await.unwrap_or_else(|_| panic!("no session left the login"));
    engine.stop().await;
}

/// The app signs the service in without its accounts, so they come from the settings. The agents never answer here: the
/// service still stops.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_starts_on_the_account_that_its_organization_chose() {
    let settings =
        json!({ "claudeAccount": "a_1", "orgAccounts": { "acme": { "claude": "a_2" } }, "rotateAccounts": false });
    let engine = EngineWithLogins::start("svc-org-account", &settings, "a_1").await;
    assert_eq!(engine.session().await, "a_2");
    engine.stop().await;
}

/// A service with Claude Code's own login and its accounts `a_1` and `a_2`. They have used 97% of a limit, and the one
/// with room 5%. The agent tells it once the file `answer` is in `root`.
struct EngineWithLogins {
    local: LocalService,
    app: Remote,
    project: Value,
    root: PathBuf,
    _stop: StopService,
    _gateway: Gateway,
}

impl EngineWithLogins {
    async fn start(name: &str, settings: &Value, room: &str) -> EngineWithLogins {
        use std::os::unix::fs::PermissionsExt as _;

        let root = common::root(name);
        let gateway = Gateway::start().await;
        let claude = root.join("claude");
        // It answers the plan's questions itself, and leaves a session to the stand-in.
        let script = format!(
            r#"#!/bin/sh
case "$*" in
*--no-session-persistence*)
    while [ -d '{root}' ] && [ ! -e '{root}/answer' ]; do sleep 0.05; done
    case "$CLAUDE_CONFIG_DIR" in */{room}) used=5 ;; *) used=97 ;; esac
    answer() {{ echo '{{"type":"control_response","response":{{"subtype":"success","request_id":"'$1'","response":'$2'}}}}'; }}
    while read -r asked; do
        case "$asked" in
        *get_usage*) answer usage '{{"rate_limits_available":true,"rate_limits":{{"five_hour":{{"utilization":'$used'}}}}}}' ;;
        *) answer init '{{"account":{{"email":"ana@acme.test","subscriptionType":"max"}}}}' ;;
        esac
    done
    exit ;;
*--input-format*) echo "$CLAUDE_CONFIG_DIR" >> '{root}/accounts' ;;
esac
exec '{fake}' "$@"
"#,
            root = root.display(),
            fake = env!("CARGO_BIN_EXE_fake-claude"),
        );
        std::fs::write(&claude, script).unwrap_or_else(|e| panic!("{e}"));
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap_or_else(|e| panic!("{e}"));
        for account in ["a_1", "a_2"] {
            std::fs::create_dir_all(root.join("data/accounts/claude").join(account)).unwrap_or_else(|e| panic!("{e}"));
        }
        let file = root.join("named/settings.json");
        std::fs::create_dir_all(root.join("named")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(&file, settings.to_string()).unwrap_or_else(|e| panic!("{e}"));
        let mut local = service(&root, &gateway.url, Duration::from_secs(600), None);
        local
            .env
            .push(("NEXUS_CLAUDE_BIN".into(), claude.to_string_lossy().into_owned()));
        // Never the login of the person who runs the test.
        let own = root.join("home/.claude").to_string_lossy().into_owned();
        local.env.push(("CLAUDE_CONFIG_DIR".into(), own));
        local
            .command
            .extend(["--settings".into(), file.to_string_lossy().into_owned()]);
        let stop = StopService(local.clone());
        let (app, _heard, _view) = connected(&local).await;
        let repo = root.join("repo");
        let _ = std::fs::create_dir_all(&repo);
        let project = call(&app, "wb_project_add", json!({ "path": repo })).await;
        EngineWithLogins {
            local,
            app,
            project,
            root,
            _stop: stop,
            _gateway: gateway,
        }
    }

    async fn stop(&self) {
        self.app.close();
        assert_eq!(self.local.stop().await, Ok(true));
    }

    /// Starts a session, and answers the folder of the login that it runs on. The call that creates the session waits for
    /// its start, so the limit covers it too. An unanswered reading takes 20 seconds.
    async fn session(&self) -> String {
        let folders = || std::fs::read_to_string(self.root.join("accounts")).unwrap_or_default();
        let before = folders().lines().count();
        let started = tokio::time::timeout(Duration::from_secs(10), async {
            call(
                &self.app,
                "wb_thread_create",
                json!({
                    "projectId": self.project["id"], "agent": "claude", "model": null, "permissionMode": "default",
                    "effort": null, "via": "subscription", "text": "hello", "images": [], "worktree": null,
                }),
            )
            .await;
            loop {
                if let Some(folder) = folders().lines().nth(before) {
                    return folder.rsplit('/').next().unwrap_or_default().to_string();
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });
        started
            .await
            .unwrap_or_else(|_| panic!("the session did not start in time"))
    }
}

impl Drop for EngineWithLogins {
    fn drop(&mut self) {
        // No agent waits on after the test. A test that failed keeps the service's log for [`StopService`].
        let _ = std::fs::write(self.root.join("answer"), "");
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}
