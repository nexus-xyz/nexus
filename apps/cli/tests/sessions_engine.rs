//! `nexus sessions` on a computer where the desktop app was never installed: the real `nexus` program, in a home folder
//! of its own, with the stand-in `claude` and a stand-in Gateway. No network.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::{Value, json};

mod keeps_nothing;

/// Gateway's stand-in: it names the login's organization, allows plans in it, and opens agent sessions.
fn gateway(runtime: &tokio::runtime::Runtime) -> String {
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        let app = Router::new().fallback(|request: Request| async move {
            let path = request.uri().path();
            let (status, body) = if path == "/v1/tenants/me" {
                (StatusCode::OK, json!({"tenant": {"id": "t_1", "slug": "acme"}}))
            } else if path == nexus_client::team::ORG_SETTINGS {
                // Without it nobody knows who may pay, and a session does not start.
                (StatusCode::OK, json!({"agentSubscriptions": true}))
            } else if path.ends_with("/token") || path.ends_with("tools-token") {
                let error = json!({"error": {"message": "no such endpoint", "code": "not_found"}});
                (StatusCode::NOT_FOUND, error)
            } else {
                (StatusCode::OK, json!({"id": "ns_local", "data": []}))
            };
            (status, axum::Json(body)).into_response()
        });
        drop(nexus_task::spawn(async move { axum::serve(listener, app).await }));
        url
    })
}

/// A home folder with nothing of Nexus in it but the CLI's login.
struct Home(PathBuf);

impl Home {
    fn new(name: &str, gateway: &str) -> Home {
        // Short: a Unix socket's path has a limit.
        let root = std::env::temp_dir().join(format!("nx-{name}-{}", std::process::id()));
        for folder in ["home", "nexus", "repo", "claude"] {
            std::fs::create_dir_all(root.join(folder)).expect("folder");
        }
        let login = json!({"url": gateway, "apiKey": "nxc_fixture"});
        std::fs::write(root.join("nexus/config.json"), login.to_string()).expect("login");
        Home(root)
    }

    fn nexus(&self, args: &[&str]) -> Output {
        self.run(Path::new(env!("CARGO_BIN_EXE_nexus")), args)
    }

    fn run(&self, program: &Path, args: &[&str]) -> Output {
        Command::new(program)
            .args(args)
            .current_dir(self.0.join("repo"))
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", self.0.join("home"))
            .env("NEXUS_CONFIG", self.0.join("nexus/config.json"))
            // No login shell to ask for `PATH`.
            .env("SHELL", "")
            .env("CI", "1")
            // Half of what a thread has. A session's start is the deepest call here, and one that needs more than this
            // leaves no room for the next change. Box the large futures on its way (`nexus_task::boxed`).
            .env("RUST_MIN_STACK", "1048576")
            .env("NEXUS_CLAUDE_BIN", env!("CARGO_BIN_EXE_fake-claude"))
            .env("FAKE_CLAUDE_DIR", self.0.join("claude"))
            .output()
            .expect("nexus runs")
    }

    fn answer(&self, args: &[&str]) -> Value {
        let output = self.nexus(args);
        assert!(output.status.success(), "{args:?}: {output:?}\n{}", self.log());
        serde_json::from_slice(&output.stdout).expect("JSON")
    }

    /// What the engine offers, as it says on connect.
    async fn features(&self) -> Vec<String> {
        let token = std::fs::read_to_string(self.engine().join("token")).expect("the engine's token");
        let socket = tokio::net::UnixStream::connect(self.engine().join("run/engine.sock")).await;
        let opened = nexus_remote::client::open(Box::new(socket.expect("the engine")), token.trim(), None).await;
        let (connection, info, _pushes) = opened.expect("a connection");
        connection.close();
        info.features
    }

    /// Attaches a pull request to a session, as its agent does.
    async fn attach(&self, session: &str, pull: &str) {
        let token = std::fs::read_to_string(self.engine().join("token")).expect("the engine's token");
        let socket = tokio::net::UnixStream::connect(self.engine().join("run/engine.sock")).await;
        let opened = nexus_remote::client::open(Box::new(socket.expect("the engine")), token.trim(), None).await;
        // The connection ends when nothing takes its pushes.
        let (connection, _, _pushes) = opened.expect("a connection");
        let args = json!({"threadId": session, "urls": [pull]});
        let attached = connection.call("wb_attach_pull_requests", args).await;
        attached.expect("attached");
        connection.close();
    }

    fn engine(&self) -> PathBuf {
        self.0.join("nexus/engine")
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.engine().join("service.log")).unwrap_or_default()
    }

    /// The running engine's process.
    fn pid(&self) -> Option<i32> {
        let lock = self.engine().join("run/host.lock");
        let held = std::fs::File::open(&lock).ok()?.try_lock_shared().is_err();
        held.then(|| std::fs::read_to_string(&lock).ok()?.trim().parse().ok())?
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        if let Some(pid) = self.pid() {
            let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), nix::sys::signal::Signal::SIGTERM);
            let until = Instant::now() + Duration::from_secs(10);
            while self.pid().is_some() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn text(output: &Output) -> String {
    [&output.stdout, &output.stderr]
        .map(|part| String::from_utf8_lossy(part))
        .concat()
}

fn written(repo: &Path) -> bool {
    std::fs::read_dir(repo).expect("the project").count() > 0
}

#[test]
fn a_session_runs_with_no_desktop_app() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let home = Home::new("engine", &gateway(&runtime));

    // Before the first start, nothing runs in the background.
    let before = home.nexus(&["sessions", "list"]);
    assert_eq!(before.status.code(), Some(1));
    assert!(text(&before).contains("Nexus for desktop is not running"), "{before:?}");
    assert_eq!(home.pid(), None);

    let started = home.answer(&[
        "sessions",
        "start",
        "write a file",
        "--agent",
        "claude",
        "--folder",
        "--json",
    ]);
    let id = started["id"].as_str().expect("an id").to_owned();
    let waited = home.nexus(&["sessions", "wait", &id, "--timeout", "60"]);
    assert_eq!(text(&waited), format!("session {id} finished\n"), "{}", home.log());
    assert!(
        written(&home.0.join("repo")),
        "the agent worked in the project's folder"
    );

    let shown = home.answer(&["sessions", "show", &id, "--json"]);
    assert_eq!(shown["status"], "idle");
    assert_eq!(shown["turns"][0]["prompt"], "write a file");
    assert_eq!(shown["turns"][0]["status"], "completed");

    // A second message goes to the same engine.
    let engine = home.pid().expect("the engine runs");
    assert!(home.nexus(&["sessions", "send", &id, "write again"]).status.success());
    assert!(
        home.nexus(&["sessions", "wait", &id, "--timeout", "60"])
            .status
            .success()
    );
    let listed = home.answer(&["sessions", "list", "--json"]);
    assert_eq!(listed["sessions"][0]["id"], json!(id));
    assert_eq!(
        home.answer(&["sessions", "show", &id, "--json"])["turns"][1]["prompt"],
        "write again"
    );
    assert_eq!(home.pid(), Some(engine));

    // With no app, nobody could press Run in a Terminal tab: the agent keeps its own shell, and the CLI answers it.
    let features = runtime.block_on(home.features());
    assert!(
        !features
            .iter()
            .any(|feature| feature == nexus_workbench::terminal::FEATURE),
        "{features:?}"
    );
    for (word, says) in [("yes", "Allowed:"), ("no", "Refused:")] {
        assert!(home.nexus(&["sessions", "send", &id, "use a tool"]).status.success());
        let asks = home.nexus(&["sessions", "wait", &id, "--timeout", "60"]);
        assert_eq!(asks.status.code(), Some(3), "{asks:?}");
        assert!(text(&asks).contains(&format!("nexus sessions answer {id}")), "{asks:?}");
        let shown = home.answer(&["sessions", "show", &id, "--json"]);
        assert_eq!(shown["asks"][0]["kind"], "approval", "{shown}");
        let summary = shown["asks"][0]["summary"].as_str().expect("what it asks");
        // The summary is the agent's own words. The person sees the command itself.
        assert_eq!(summary, "Print hi");
        let printed = text(&home.nexus(&["sessions", "show", &id]));
        assert!(
            printed.contains("Asks: Print hi\nBash: echo hi\nnexus sessions answer"),
            "{printed}"
        );
        let other = home.nexus(&["sessions", "answer", &id, word, "--request", "other"]);
        assert!(text(&other).contains("does not ask that now"), "{other:?}");
        assert_eq!(
            text(&home.nexus(&["sessions", "answer", &id, word])),
            format!("{says} {summary}\n")
        );
        let ended = home.nexus(&["sessions", "wait", &id, "--timeout", "60"]);
        assert_eq!(text(&ended), format!("session {id} finished\n"));
        let shown = home.answer(&["sessions", "show", &id, "--json"]);
        assert!(shown["asks"].is_null(), "{shown}");
    }
    let nothing = home.nexus(&["sessions", "answer", &id, "yes"]);
    assert_eq!(nothing.status.code(), Some(1), "{nothing:?}");

    // Names, as in the app: unique in any case, and a word for the session.
    assert_eq!(
        home.answer(&["sessions", "name", &id, "Lead", "--json"])["name"],
        "Lead"
    );
    assert_eq!(home.answer(&["sessions", "show", "lead", "--json"])["id"], json!(id));
    let taken = home.nexus(&["sessions", "start", "more", "--name", "LEAD"]);
    assert!(text(&taken).contains(&format!("LEAD is taken by {id}.")), "{taken:?}");
    let second = home.answer(&[
        "sessions", "start", "more", "--agent", "claude", "--folder", "--name", "helper", "--json",
    ]);
    assert_eq!(second["name"], "helper");
    let second = second["id"].as_str().expect("an id").to_owned();
    let cleared = home.nexus(&["sessions", "name", "helper", "--clear"]);
    assert_eq!(text(&cleared), format!("{second} has no name now.\n"));

    // The filters. A pull request's owner is found by its link, too.
    let ids = |args: &[&str]| -> Vec<Value> {
        let listed = home.answer(&[&["sessions", "list", "--json"], args].concat());
        let sessions = listed["sessions"].as_array().expect("sessions").iter();
        sessions.map(|session| session["id"].clone()).collect()
    };
    assert_eq!(ids(&["--project", "."]).len(), 2);
    assert_eq!(ids(&["--project", "repo", "--limit", "1"]).len(), 1);
    let unknown = home.nexus(&["sessions", "list", "--project", "other"]);
    assert!(text(&unknown).contains("No open project is named other"), "{unknown:?}");
    let pull = "https://github.com/acme/repo/pull/7";
    let none = home.nexus(&["sessions", "list", "--pr", "acme/repo#7"]);
    assert_eq!(text(&none), "No session holds acme/repo#7.\n");
    runtime.block_on(home.attach(&id, pull));
    let held = home.answer(&["sessions", "list", "--pr", "acme/repo#7", "--json"]);
    assert_eq!(held["sessions"].as_array().map(Vec::len), Some(1));
    assert_eq!(held["sessions"][0]["id"], json!(id));
    assert_eq!(held["sessions"][0]["pullRole"], "attacher");
    assert_eq!(held["sessions"][0]["pullRequests"], json!([pull]));
    assert_eq!(held["sessions"][0]["project"]["name"], "repo");
    assert_eq!(home.answer(&["sessions", "show", pull, "--json"])["id"], json!(id));

    assert!(home.nexus(&["auth", "logout"]).status.success());
    assert_eq!(home.pid(), None, "signing out stops the engine");
}
