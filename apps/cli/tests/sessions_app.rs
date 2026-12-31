//! `nexus sessions` with Nexus for desktop on this computer: the app's engine runs, and lets other programs in only while
//! the person allows it (nexus-host's `outside`). The real `nexus` program, and the engine as the app starts it, in a
//! folder of their own. No network.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use nexus_remote::local::SocketAccess;
use serde_json::{Value, json};

const CLOSED: &str = "Open Nexus and turn on Settings › Privacy › Let other apps control sessions.";

/// The app's engine, and the folders of a computer that has the app.
struct App {
    root: PathBuf,
    engine: Child,
}

impl App {
    fn new(name: &str) -> App {
        // Short: a Unix socket's path has a limit.
        let root = std::env::temp_dir().join(format!("nx-{name}-{}", std::process::id()));
        for folder in ["home", "data", "config", "repo"] {
            std::fs::create_dir_all(root.join(folder)).expect("folder");
        }
        let app = |root: PathBuf, engine| App { root, engine };
        let settings = root.join("config/settings.json");
        std::fs::write(&settings, json!({"outsideAccess": false}).to_string()).expect("settings");
        let log = std::fs::File::create(root.join("engine.log")).expect("a log");
        let engine = Command::new(env!("CARGO_BIN_EXE_nexus"))
            .arg("__engine")
            .args(["--data", &text(&root.join("data"))])
            .args(["--socket", &text(&root.join("s.sock"))])
            .args(["--settings", &text(&settings)])
            .args(["--idle-exit", "600"])
            .env("HOME", root.join("home"))
            .env("USERPROFILE", root.join("home"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .expect("the engine starts");
        let app = app(root, engine);
        app.until("the engine listens", || app.listens());
        app
    }

    fn listens(&self) -> bool {
        let run = self.root.join("data/run");
        run.join("host.port").exists() || self.root.join("s.sock").exists()
    }

    fn switch(&self, on: bool) {
        let settings = json!({"outsideAccess": on}).to_string();
        std::fs::write(self.root.join("config/settings.json"), settings).expect("settings");
        let file = self.root.join("data").join(nexus_host::outside::FILE);
        self.until("the engine follows the switch", || file.exists() == on);
    }

    fn outside(&self) -> Value {
        let file = self.root.join("data").join(nexus_host::outside::FILE);
        serde_json::from_str(&std::fs::read_to_string(file).expect("the file")).expect("JSON")
    }

    fn until(&self, what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !done() {
            assert!(Instant::now() < deadline, "{what}\n{}", self.log());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.root.join("engine.log")).unwrap_or_default()
    }

    /// `nexus` with only the app on this computer: no login of its own.
    fn nexus(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_nexus"));
        command
            .args(args)
            .current_dir(self.root.join("repo"))
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", self.root.join("home"))
            .env("USERPROFILE", self.root.join("home"))
            .env("NEXUS_CONFIG", self.root.join("home/config.json"))
            .env("NEXUS_DESKTOP_DATA_DIR", self.root.join("data"))
            .env("CI", "1")
            .envs(env.iter().copied());
        // Windows sockets need the system's folder.
        for name in ["SystemRoot", "TEMP", "TMP"] {
            if let Ok(value) = std::env::var(name) {
                command.env(name, value);
            }
        }
        command.output().expect("nexus runs")
    }

    /// Where the engine listens, with `token`.
    fn access(&self, token: &str) -> SocketAccess {
        #[cfg(unix)]
        let access = SocketAccess {
            socket: self.root.join("s.sock"),
            token: token.into(),
        };
        #[cfg(not(unix))]
        let access = SocketAccess {
            port: std::fs::read_to_string(self.root.join("data/run/host.port"))
                .expect("the port")
                .trim()
                .parse()
                .expect("a port"),
            token: token.into(),
        };
        access
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.engine.kill();
        let _ = self.engine.wait();
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn said(output: &Output) -> String {
    [&output.stdout, &output.stderr]
        .map(|part| String::from_utf8_lossy(part))
        .concat()
}

#[test]
fn the_cli_reaches_the_apps_sessions_only_while_the_app_lets_it() {
    let app = App::new("app");

    // Off: refused, and it says how to turn it on.
    let off = app.nexus(&["sessions", "list"], &[]);
    assert_eq!(off.status.code(), Some(1), "{off:?}");
    assert!(said(&off).contains(CLOSED), "{off:?}");

    // On: the app's sessions, with no login of the CLI's own.
    app.switch(true);
    let listed = app.nexus(&["sessions", "list", "--json"], &[]);
    assert!(listed.status.success(), "{listed:?}\n{}", app.log());
    let listed: Value = serde_json::from_slice(&listed.stdout).expect("JSON");
    assert_eq!(listed["sessions"], json!([]));

    // Run in a session, a change needs a person outside it. A read goes.
    let in_session = [("NEXUS_SESSION_ID", "t_fixture")];
    let refused = app.nexus(&["sessions", "start", "hi", "--folder"], &in_session);
    assert!(
        said(&refused).contains("needs a person outside the session"),
        "{refused:?}"
    );
    assert!(app.nexus(&["sessions", "list"], &in_session).status.success());

    // The token is required: another one is refused.
    let file = app.root.join("data").join(nexus_host::outside::FILE);
    let mut outside = app.outside();
    let token = outside["token"].as_str().expect("a token").to_owned();
    outside["token"] = json!("not-the-outside-token-of-this-engine-0123");
    std::fs::write(&file, outside.to_string()).expect("a wrong token");
    let wrong = app.nexus(&["sessions", "list"], &[]);
    assert_eq!(wrong.status.code(), Some(1), "{wrong:?}");
    assert!(said(&wrong).contains(CLOSED), "{wrong:?}");

    // The outside token signs nothing in, and stops nothing.
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    runtime.block_on(async {
        let access = app.access(&token);
        let stream = access.connect().await.expect("the engine");
        let opened = nexus_remote::client::open(stream, &token, None).await;
        let (connection, _, _pushes) = opened.expect("the outside token opens it");
        let sign_in =
            json!({"gateway": "https://gateway.invalid", "token": "nxc_other", "scope": "gateway.invalid|org"});
        for (call, args) in [("host_sign_in", sign_in), ("host_stop", Value::Null)] {
            let refused = connection.call(call, args).await.expect_err(call);
            assert!(
                refused.to_string().contains(nexus_host::outside::REFUSED),
                "{call}: {refused}"
            );
        }
        connection.close();
    });
    assert!(app.listens(), "the engine still runs");

    // Off again: the file goes, and the CLI is refused.
    app.switch(false);
    let off = app.nexus(&["sessions", "list"], &[]);
    assert!(said(&off).contains(CLOSED), "{off:?}");
}
