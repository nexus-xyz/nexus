//! The app's own background service on this computer: `nexus-host` run from the app's own binary, so Code
//! sessions keep running when the app quits or crashes (nexus-host's src/local.rs is the other side). A
//! [`LocalService`] is a [`Link`]: a [`crate::machine::Remote`] over it reconnects, catches up from the event log and
//! replaces a service of another version once it is idle, exactly as for a server.
//!
//! - **Started detached.** Its own process group, standard input and output closed, its errors in `service.log` in the
//!   app's data folder. It is not the app's child for long: when the app quits or crashes it keeps running.
//! - **Reached only by this person.** A Unix socket (0600, in a 0700 folder), never a TCP port, and the token in the
//!   service's folder (0600) in the hello.
//! - **Signed in by the app.** Each hello carries the app's Gateway sign-in; with none (signed out) no service starts.
//! - **Stopped with its agents.** SIGTERM: the service stops every agent's whole process group, as quitting the app
//!   does, then lets go of its lock. One that has not after a minute is killed.
//!
//! The store keeps `run/host.lock` and `workbench.sqlite3`. With the sandbox off, it also keeps the token.
//! With the sandbox on, Desktop keeps the token and socket under its closed `~/.nexus` folder.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use serde_json::Value;

use crate::Result;
use crate::machine::{Link, Opened};

/// How long a new service has to start listening.
const START_TIMEOUT: Duration = Duration::from_secs(20);

/// How long a stopping service has to stop its agents before it is killed.
const STOP_TIMEOUT: Duration = Duration::from_secs(60);

/// The log is started over once it is this big.
const LOG_LIMIT: u64 = 1 << 20;

/// The app's Gateway sign-in now, as the service takes it (`{ gateway, token, scope }`); None when signed out.
pub type SignIn = Arc<dyn Fn() -> Option<Value> + Send + Sync>;

const MODE_GRACE: Duration = Duration::from_millis(350);

/// What a protected window says when an older service already runs.
pub const LEGACY_SERVICE: &str = "The background service does not use protected credentials. It may be from an older version. In Settings › App, turn off Keep agents running when Nexus quits. Quit and open Nexus again. You can turn the setting on again afterwards.";
/// What an ordinary window says when a protected service already runs.
pub const PROTECTED_SERVICE: &str = "The background service uses protected credentials. In Settings › App, turn off Keep agents running when Nexus quits. Quit and open Nexus again. You can turn the setting on again afterwards.";

/// The app's service: how to start it and where it is.
#[derive(Clone)]
pub struct LocalService {
    /// The binary, and the words before the flags: `nexus-desktop service`, or `nexus-host local` in the tests.
    pub program: PathBuf,
    pub command: Vec<String>,
    /// The app's data folder: the lock, log and event log. With the sandbox off, it also holds the token.
    pub data: PathBuf,
    /// Desktop's protected credentials, even if this window wants to keep the sandbox off.
    pub protected_credentials: Option<ProtectedCredentials>,
    /// Where a service without protected credentials listens.
    pub socket: PathBuf,
    /// The app's worktree and review folders.
    pub worktrees: Option<PathBuf>,
    pub reviews: Option<PathBuf>,
    /// How long it stays with no app and nothing busy.
    pub idle_exit: Duration,
    /// The app's own binary, for the built-in Nexus server its agents start (`--mcp`). None: they get none.
    pub app_program: Option<PathBuf>,
    /// More environment for the service and so its agents (the tests' stand-in agents).
    pub env: Vec<(String, String)>,
    /// The app's version: a service of another version is replaced once it is idle. None: never.
    pub version: Option<String>,
    pub sign_in: SignIn,
}

/// Locate either service mode, and apply the window's setting on the next start.
#[derive(Clone)]
pub struct ProtectedCredentials {
    pub paths: nexus_workbench::desktop_service::ProtectedPaths,
    pub wanted: bool,
}

impl LocalService {
    fn lock(&self) -> PathBuf {
        self.data.join("run").join("host.lock")
    }

    pub fn log(&self) -> PathBuf {
        self.data.join("service.log")
    }

    /// The flags nexus-host's `local::Options` reads.
    fn flags(&self) -> Vec<String> {
        let mut args = vec![
            "--data".to_string(),
            self.data.to_string_lossy().into_owned(),
            "--socket".to_string(),
            self.socket.to_string_lossy().into_owned(),
            "--idle-exit".to_string(),
            self.idle_exit.as_secs().to_string(),
        ];
        for (flag, dir) in [
            ("--worktrees", &self.worktrees),
            ("--reviews", &self.reviews),
            ("--app-program", &self.app_program),
        ] {
            if let Some(dir) = dir {
                args.push(flag.to_string());
                args.push(dir.to_string_lossy().into_owned());
            }
        }
        args
    }

    /// The running service's process id; None when none runs.
    pub fn running(&self) -> Option<i32> {
        held(&self.lock()).then(|| {
            std::fs::read_to_string(self.lock())
                .ok()
                .and_then(|pid| pid.trim().parse().ok())
        })?
    }

    fn legacy_token(&self) -> Result<String> {
        let token = std::fs::read_to_string(self.data.join("token"))
            .map_err(|error| format!("Could not read the background service's token: {error}"))?;
        let token = token.trim();
        if token.len() < 32 {
            return Err("The background service's token is not there yet.".into());
        }
        Ok(token.to_string())
    }

    fn wanted_protection(&self) -> Option<&nexus_workbench::desktop_service::ProtectedPaths> {
        self.protected_credentials
            .as_ref()
            .filter(|credentials| credentials.wanted)
            .map(|credentials| &credentials.paths)
    }

    fn observe(&self) -> Result<Availability> {
        let Some(pid) = self.running() else {
            return Ok(Availability::Waiting);
        };
        let protected = self
            .protected_credentials
            .as_ref()
            .is_some_and(|credentials| credentials.paths.active_process() == Some(pid));
        let socket = match (self.wanted_protection(), protected) {
            (Some(paths), true) => paths.socket()?,
            (None, false) => self.socket.clone(),
            (Some(_), false) => return Ok(Availability::Mismatch(LEGACY_SERVICE)),
            (None, true) => return Ok(Availability::Mismatch(PROTECTED_SERVICE)),
        };
        if !socket.exists() {
            return Ok(Availability::Waiting);
        }
        let token = match self.wanted_protection() {
            Some(paths) => paths.token()?,
            None => match self.legacy_token() {
                Ok(token) => token,
                Err(_) => return Ok(Availability::Waiting),
            },
        };
        Ok(Availability::Ready(SocketAccess { socket, token }))
    }

    /// Starts the service unless one runs, and waits until it listens.
    pub async fn start(&self) -> Result<()> {
        self.start_and_locate().await.map(drop)
    }

    async fn start_and_locate(&self) -> Result<SocketAccess> {
        if let Some(paths) = self.wanted_protection() {
            paths.socket()?;
        }
        let local = self.clone();
        nexus_task::spawn_blocking(move || {
            if local.running().is_none() {
                local.spawn()?;
            }
            Ok::<_, String>(())
        })
        .await
        .map_err(|error| error.to_string())??;

        let probe = self.clone();
        let access = wait_for_access(move || {
            let local = probe.clone();
            async move {
                nexus_task::spawn_blocking(move || local.observe())
                    .await
                    .map_err(|error| error.to_string())?
            }
        })
        .await?;
        let Some(access) = access else {
            let log = self.log();
            let last = nexus_task::spawn_blocking(move || last_line(&log)).await.ok().flatten();
            return Err(format!(
                "The background service did not start{}",
                last.map(|line| format!(": {line}")).unwrap_or_else(|| ".".into())
            ));
        };
        Ok(access)
    }

    fn spawn(&self) -> Result<()> {
        use std::os::unix::process::CommandExt as _;
        create_data(&self.data)?;
        let log = open_log(&self.log())?;
        let mut command = nexus_workbench::process::command(&self.program);
        command
            .args(&self.command)
            .args(self.flags())
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(log)
            // Its own group: a Ctrl-C or a hangup meant for the app's terminal does not reach it.
            .process_group(0);
        let mut child = command
            .spawn()
            .map_err(|e| format!("Could not start the background service: {e}"))?;
        // Reaped when it ends while the app still runs; after the app is gone, the system reaps it.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    /// Stops the running service and waits for it: its agents, their MCP servers and shells end first. True when one
    /// ran.
    pub async fn stop(&self) -> Result<bool> {
        use nix::sys::signal::{Signal, kill};
        use nix::unistd::Pid;
        let Some(pid) = self.running() else {
            return Ok(false);
        };
        kill(Pid::from_raw(pid), Signal::SIGTERM)
            .map_err(|e| format!("Could not stop the background service ({pid}): {e}"))?;
        let started = Instant::now();
        while started.elapsed() < STOP_TIMEOUT {
            if !held(&self.lock()) {
                return Ok(true);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
        tokio::time::sleep(Duration::from_millis(500)).await;
        Err(format!(
            "The background service ({pid}) did not stop within a minute and was killed."
        ))
    }

    /// End a sign-in's service and wait for the store lock. Leave a slow service running for Retry.
    pub async fn stop_for_sign_out(&self) -> Result<()> {
        self.wait_for_sign_out(STOP_TIMEOUT).await
    }

    async fn wait_for_sign_out(&self, timeout: Duration) -> Result<()> {
        use nix::sys::signal::{Signal, kill};
        use nix::unistd::Pid;
        let lock = self.lock();
        if !held(&lock) {
            return Ok(());
        }
        let pid = self.running().filter(|pid| *pid > 0);
        if let Some(pid) = pid
            && let Err(error) = kill(Pid::from_raw(pid), Signal::SIGTERM)
            && held(&lock)
        {
            return Err(format!("Could not stop the background service: {error}"));
        }
        let started = Instant::now();
        while held(&lock) {
            if started.elapsed() >= timeout {
                return Err("The background service still holds the sessions store. Try again.".into());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Ok(())
    }
}

struct SocketAccess {
    socket: PathBuf,
    token: String,
}

enum Availability {
    Waiting,
    Mismatch(&'static str),
    Ready(SocketAccess),
}

async fn wait_for_access<F, Fut>(mut observe: F) -> Result<Option<SocketAccess>>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<Availability>> + Send,
{
    let started = tokio::time::Instant::now();
    let mut mismatch = None;
    while started.elapsed() < START_TIMEOUT {
        match observe().await? {
            Availability::Ready(access) => return Ok(Some(access)),
            Availability::Mismatch(error) => {
                let since = mismatch.get_or_insert_with(tokio::time::Instant::now);
                if since.elapsed() >= MODE_GRACE {
                    return Err(error.into());
                }
            }
            Availability::Waiting => mismatch = None,
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(None)
}

impl Link for LocalService {
    fn open(&self) -> BoxFuture<'_, Result<Opened>> {
        Box::pin(async move {
            let sign_in = (self.sign_in)().ok_or("Sign in to Nexus to run Code sessions.")?;
            let mut access = self.start_and_locate().await?;
            let stream = match tokio::net::UnixStream::connect(access.socket.clone()).await {
                Ok(stream) => stream,
                // Only the legacy connection keeps its existing automatic recovery.
                Err(_) if self.wanted_protection().is_none() => {
                    if let Some(credentials) = &self.protected_credentials {
                        let until = tokio::time::Instant::now() + MODE_GRACE;
                        loop {
                            let paths = credentials.paths.clone();
                            let active = nexus_task::spawn_blocking(move || paths.active_process().is_some())
                                .await
                                .map_err(|error| error.to_string())?;
                            if active {
                                return Err(PROTECTED_SERVICE.into());
                            }
                            if tokio::time::Instant::now() >= until {
                                break;
                            }
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                    }
                    self.stop().await?;
                    access = self.start_and_locate().await?;
                    tokio::net::UnixStream::connect(access.socket.clone())
                        .await
                        .map_err(|error| format!("Could not reach the background service: {error}"))?
                }
                Err(error) => return Err(format!("Could not reach the protected background service: {error}")),
            };
            Ok(Opened {
                stream: Box::new(stream),
                token: access.token,
                version: self.version.clone(),
                keep: None,
                protects_running_version: false,
                sign_in: Some(sign_in),
            })
        })
    }

    /// Replaces the service with this app's version. The Remote asks only when no session is busy.
    fn update(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.stop().await?;
            self.start().await
        })
    }
}

/// A service of another version that was busy when the app connected is replaced once it is idle: checked every
/// minute until the relay closes.
pub async fn update_when_idle(remote: crate::machine::Remote) {
    use crate::machine::Status;
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        if !matches!(remote.status(), Status::Connected { update: Some(_), .. }) {
            if remote.is_closed() {
                return;
            }
            continue;
        }
        let idle = remote.sessions_running().await == Some(false);
        if idle && let Err(error) = remote.update().await {
            eprintln!("nexus-desktop: background service: update: {error}");
        }
    }
}

/// Whether a process holds `lock` (nexus-host's `Lock`, an exclusive `flock`).
fn held(lock: &Path) -> bool {
    let Ok(file) = std::fs::File::open(lock) else {
        return false;
    };
    matches!(file.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
}

/// The data folder, made if missing (the service makes it private).
fn create_data(data: &Path) -> Result<()> {
    std::fs::create_dir_all(data).map_err(|e| format!("Could not create {}: {e}", data.display()))
}

/// `service.log`, readable by this person only, started over once it is large.
fn open_log(path: &Path) -> Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let large = std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_LIMIT);
    std::fs::OpenOptions::new()
        .create(true)
        .append(!large)
        .write(true)
        .truncate(large)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("Could not open {}: {e}", path.display()))
}

fn last_line(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(data: PathBuf) -> LocalService {
        LocalService {
            program: PathBuf::from("/nonexistent/nexus-desktop"),
            command: vec!["service".into()],
            data,
            socket: PathBuf::from("/run/user/1/nexus-desktop/service.sock"),
            worktrees: Some(PathBuf::from("/w")),
            reviews: None,
            idle_exit: Duration::from_secs(60),
            app_program: Some(PathBuf::from("/nonexistent/nexus-desktop")),
            env: vec![],
            protected_credentials: None,
            version: None,
            sign_in: Arc::new(|| None),
        }
    }

    #[test]
    fn says_where_its_files_are() {
        let local = service(PathBuf::from("/d"));
        assert_eq!(
            local.flags(),
            [
                "--data",
                "/d",
                "--socket",
                "/run/user/1/nexus-desktop/service.sock",
                "--idle-exit",
                "60",
                "--worktrees",
                "/w",
                "--app-program",
                "/nonexistent/nexus-desktop"
            ]
        );
        assert_eq!(local.running(), None);
    }

    fn credentials_fixture(wanted: bool) -> (tempfile::TempDir, LocalService) {
        let temp = tempfile::tempdir().expect("service fixture");
        let mut local = service(temp.path().join("data"));
        std::fs::create_dir_all(local.data.join("run")).expect("run folder");
        local.socket = temp.path().join("service.sock");
        local.version = Some("test-version".into());
        local.sign_in = Arc::new(|| Some(serde_json::json!({"scope": "test"})));
        let paths = nexus_workbench::desktop_service::ProtectedPaths::new(temp.path(), &local.data)
            .expect("protected credentials");
        local.protected_credentials = Some(ProtectedCredentials { paths, wanted });
        (temp, local)
    }

    const LEGACY_TOKEN: &str = "legacy-token-fixture-legacy-token-fixture";

    fn hold_lock(path: &Path, pid: u32) -> std::fs::File {
        let file = std::fs::File::create(path).expect("lock file");
        file.lock().expect("hold service lock");
        std::fs::write(path, format!("{pid}\n")).expect("process ID");
        file
    }

    #[tokio::test]
    async fn a_protected_window_refuses_a_live_legacy_service_before_connecting() {
        use futures::FutureExt;
        let (_temp, local) = credentials_fixture(true);
        let pid = std::process::id();
        let _lock = hold_lock(&local.lock(), pid);
        let listener = tokio::net::UnixListener::bind(&local.socket).expect("legacy listener");
        std::fs::write(local.data.join("token"), LEGACY_TOKEN).expect("legacy token");

        assert_eq!(local.open().await.err().as_deref(), Some(LEGACY_SERVICE));
        assert!(listener.accept().now_or_never().is_none());
        assert_eq!(local.running(), Some(pid as i32));
    }

    #[tokio::test]
    async fn a_window_with_the_sandbox_off_uses_legacy_credentials_with_an_invalid_marker() {
        let (_temp, local) = credentials_fixture(false);
        let pid = std::process::id();
        let _lock = hold_lock(&local.lock(), pid);
        let _listener = tokio::net::UnixListener::bind(&local.socket).expect("legacy listener");
        std::fs::write(local.data.join("token"), LEGACY_TOKEN).expect("legacy token");
        let paths = &local.protected_credentials.as_ref().expect("credentials").paths;
        let grants = paths.outside_grants().expect("profile folder");
        std::fs::create_dir(grants.with_file_name("service-auth.lock")).expect("invalid marker");

        let opened = local.open().await.expect("attach to the ordinary service");
        assert_eq!(opened.token, LEGACY_TOKEN);
        assert_eq!(opened.version, local.version);
    }

    #[tokio::test]
    async fn a_window_with_the_sandbox_off_refuses_a_protected_service_before_connecting() {
        use futures::FutureExt;
        let (_temp, local) = credentials_fixture(false);
        let _lock = hold_lock(&local.lock(), std::process::id());
        let paths = &local.protected_credentials.as_ref().expect("credentials").paths;
        let protected = paths.prepare().expect("active protected service");
        let listener = tokio::net::UnixListener::bind(&protected.socket).expect("protected listener");

        assert_eq!(local.open().await.err().as_deref(), Some(PROTECTED_SERVICE));
        assert!(listener.accept().now_or_never().is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn waits_for_a_protected_service_to_publish_its_mode() {
        let mut attempts = 0;
        let access = wait_for_access(|| {
            attempts += 1;
            let first = attempts == 1;
            async move {
                if first {
                    Ok(Availability::Mismatch(LEGACY_SERVICE))
                } else {
                    Ok(Availability::Ready(SocketAccess {
                        socket: PathBuf::from("/fixture/service.sock"),
                        token: "protected token".into(),
                    }))
                }
            }
        })
        .await
        .expect("the marker appears during startup");
        assert_eq!(attempts, 2);
        assert!(access.is_some());
    }

    #[tokio::test]
    async fn sign_out_retry_waits_for_a_service_with_a_held_lock() {
        let data = std::env::temp_dir().join(format!("nexus-remote-sign-out-{}", std::process::id()));
        let local = service(data);
        std::fs::create_dir_all(local.data.join("run")).expect("service run directory");
        let lock = std::fs::File::create(local.lock()).expect("service lock file");
        lock.lock().expect("hold service lock");
        assert!(local.wait_for_sign_out(Duration::ZERO).await.is_err());
        assert!(held(&local.lock()));
        drop(lock);
        assert!(local.stop_for_sign_out().await.is_ok());
    }

    #[tokio::test]
    async fn signed_out_it_starts_nothing() {
        let data = std::env::temp_dir().join(format!("nexus-remote-local-{}", std::process::id()));
        let local = service(data.clone());
        let opened = local.open().await;
        assert_eq!(opened.err(), Some("Sign in to Nexus to run Code sessions.".to_string()));
        assert!(!data.exists());
    }
}
