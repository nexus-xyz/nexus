//! The desktop app's own background service on every system, Windows too: started as the app starts it
//! (nexus-remote's `LocalService`, here with `nexus-host local`), reached through a `Remote` (over its Unix socket, or
//! on Windows its named pipe, with its token), reached again after a dropped connection, and stopped as the app stops
//! it (SIGTERM, or `host_stop` on Windows). No agent and no network: tests/local.rs runs the full service on Unix.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use nexus_remote::client::Pushed;
use nexus_remote::local::LocalService;
use nexus_remote::machine::{Backoff, Remote, Sink, Status};
use serde_json::{Value, json};
use tokio::sync::mpsc;

/// Hears the relay's statuses.
struct Statuses(mpsc::UnboundedSender<Status>);

impl Sink for Statuses {
    fn retire_draft(&self, _thread: &str, _target: nexus_workbench::draft_boundary::DraftTarget<'_>) {}

    fn push(&self, _: &Pushed) {}
    fn status(&self, status: &Status) {
        let _ = self.0.send(status.clone());
    }
}

/// The app's service in `root`, signed in to a Gateway that is not there (nothing here calls it).
fn service(root: &Path) -> LocalService {
    let home = root.join("home");
    let _ = std::fs::create_dir_all(&home);
    let home = home.to_string_lossy().into_owned();
    let sign_in = json!({ "gateway": "http://127.0.0.1:9", "token": "nxc_app", "scope": "http://127.0.0.1:9|acme" });
    LocalService {
        program: PathBuf::from(env!("CARGO_BIN_EXE_nexus-host")),
        command: vec!["local".into()],
        data: root.join("data"),
        protected_credentials: None,
        socket: root.join("run").join("s.sock"),
        worktrees: Some(root.join("wt")),
        reviews: Some(root.join("rv")),
        idle_exit: Duration::from_secs(120),
        app_program: None,
        env: vec![
            ("HOME".into(), home.clone()),
            ("USERPROFILE".into(), home),
            // No login shell to ask for `PATH`.
            ("SHELL".into(), String::new()),
        ],
        version: None,
        sign_in: Arc::new(move || Some(sign_in.clone())),
    }
}

/// Stops the service when the test ends, passed or not.
struct StopService(LocalService);

impl Drop for StopService {
    fn drop(&mut self) {
        let local = self.0.clone();
        let _ = std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().expect("runtime");
            runtime.block_on(local.stop())
        })
        .join();
    }
}

/// A connection of its own to the service, as the `nexus` CLI opens one: its socket, or on Windows its named pipe
/// (and no loopback port).
async fn cli_stream(local: &LocalService) -> Box<dyn nexus_remote::Duplex> {
    #[cfg(unix)]
    let stream = tokio::net::UnixStream::connect(&local.socket)
        .await
        .expect("the socket");
    #[cfg(windows)]
    let stream = {
        let run = local.data.join("run");
        assert!(!run.join("host.port").exists(), "no loopback port");
        let name = std::fs::read_to_string(run.join("host.pipe")).expect("the pipe file");
        assert!(name.starts_with(r"\\.\pipe\nexus-host-"), "{name}");
        nexus_host::client::open_pipe(name.trim()).await.expect("the pipe")
    };
    Box::new(stream)
}

/// Waits for the relay to say it is connected.
async fn connected(statuses: &mut mpsc::UnboundedReceiver<Status>) {
    tokio::time::timeout(Duration::from_secs(60), async {
        while let Some(status) = statuses.recv().await {
            if matches!(status, Status::Connected { .. }) {
                return;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the service never connected"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_app_starts_reaches_and_stops_its_service() {
    let root = std::env::temp_dir().join(format!("nexus-host-local-service-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let local = service(&root);
    let _stop = StopService(local.clone());

    // The app starts it, and says hello with its token.
    let (tx, mut statuses) = mpsc::unbounded_channel();
    let fast = Backoff {
        first: Duration::from_millis(50),
        max: Duration::from_millis(200),
        healthy: Duration::from_secs(60),
    };
    let app = Remote::start(Arc::new(local.clone()), Arc::new(Statuses(tx)), fast);
    connected(&mut statuses).await;
    assert!(local.is_running());
    // Its process id, for a force stop on Windows.
    let pid = local.data.join("run").join("host.pid");
    assert!(std::fs::read_to_string(&pid).is_ok_and(|pid| pid.trim().parse::<u32>().is_ok()));
    let status = app.call("host_status", Value::Null).await;
    assert!(status.is_ok(), "{status:?}");

    // A dropped connection is reached again, the same service.
    app.drop_connection();
    connected(&mut statuses).await;
    assert!(app.call("host_status", Value::Null).await.is_ok());

    // The `nexus` CLI reaches it with the token alone, no sign-in in its hello: the service signed in by the app
    // answers `host_sessions_tool`. `nexus-host local` has none of the app's tools (its binary sets them), so it says so.
    let token = std::fs::read_to_string(local.data.join("token")).expect("the service's token");
    let (cli, _, _) = nexus_remote::client::open(cli_stream(&local).await, token.trim(), None)
        .await
        .expect("the CLI's hello");
    let tool = json!({"name": "list_sessions", "arguments": {}});
    let refused = cli.call(nexus_remote::local::SESSIONS_TOOL_CALL, tool).await;
    assert!(
        matches!(&refused, Err(nexus_remote::CallError::Refused(error)) if error.contains("runs no sessions tools")),
        "{refused:?}"
    );
    cli.close();

    // The app stops it; it lets go of its lock and of the event log.
    app.close();
    assert_eq!(local.stop().await, Ok(true));
    assert!(!local.is_running());
    assert!(!pid.exists(), "a clean exit removes its pid file");
    let store = nexus_workbench::owner::StoreOwner::take(&local.data);
    assert!(store.is_ok(), "the service let go of the store");
    drop(store);
    let _ = std::fs::remove_dir_all(root);
}
