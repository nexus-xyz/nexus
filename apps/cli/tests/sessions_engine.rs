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

/// Gateway's stand-in: it names the login's organization, and opens agent sessions.
fn gateway(runtime: &tokio::runtime::Runtime) -> String {
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        let app = Router::new().fallback(|request: Request| async move {
            let path = request.uri().path();
            let (status, body) = if path == "/v1/tenants/me" {
                (StatusCode::OK, json!({"tenant": {"id": "t_1", "slug": "acme"}}))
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
    fn new(gateway: &str) -> Home {
        // Short: a Unix socket's path has a limit.
        let root = std::env::temp_dir().join(format!("nx-engine-{}", std::process::id()));
        for folder in ["home", "nexus", "repo", "claude"] {
            std::fs::create_dir_all(root.join(folder)).expect("folder");
        }
        let login = json!({"url": gateway, "apiKey": "nxc_fixture"});
        std::fs::write(root.join("nexus/config.json"), login.to_string()).expect("login");
        Home(root)
    }

    fn nexus(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_nexus"))
            .args(args)
            .current_dir(self.0.join("repo"))
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", self.0.join("home"))
            .env("NEXUS_CONFIG", self.0.join("nexus/config.json"))
            // No login shell to ask for `PATH`.
            .env("SHELL", "")
            .env("CI", "1")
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
    let home = Home::new(&gateway(&runtime));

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

    assert!(home.nexus(&["auth", "logout"]).status.success());
    assert_eq!(home.pid(), None, "signing out stops the engine");
}
