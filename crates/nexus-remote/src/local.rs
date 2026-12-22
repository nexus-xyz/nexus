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
//! The files are nexus-host's layout (its src/files.rs): `token`, `run/host.lock` (held while it runs, with its
//! process id) and `workbench.sqlite3`, all in the app's data folder; the socket where the app says.

use std::io::Read;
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

/// What a protected window says when a service started with the sandbox off.
pub const LEGACY_SERVICE: &str = "The background service started without the agent sandbox. In Settings › App, turn off Keep agents running when Nexus quits. Then quit and open Nexus again.";

/// The app's service: how to start it and where it is.
#[derive(Clone)]
pub struct LocalService {
    /// The binary, and the words before the flags: `nexus-desktop service`, or `nexus-host local` in the tests.
    pub program: PathBuf,
    pub command: Vec<String>,
    /// The app's data folder: the service's token, lock, log and event log.
    pub data: PathBuf,
    /// Desktop's protected credentials, even if this window wants to keep the sandbox off.
    pub protected_credentials: Option<ProtectedCredentials>,
    /// Where it listens.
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
    pub directory: PathBuf,
    pub wanted: bool,
}

impl LocalService {
    fn lock(&self) -> PathBuf {
        self.data.join("run").join("host.lock")
    }

    fn protected_service_pid(&self) -> Result<Option<i32>> {
        let Some(credentials) = &self.protected_credentials else {
            return Ok(None);
        };
        let lock = credentials
            .directory
            .join(nexus_workbench::agent_sandbox::DESKTOP_SERVICE_AUTH_LOCK);
        let read = || -> std::io::Result<Option<i32>> {
            let mut file = std::fs::File::open(&lock)?;
            match file.try_lock_shared() {
                Ok(()) => Ok(None),
                Err(std::fs::TryLockError::WouldBlock) => {
                    let mut pid = String::new();
                    file.read_to_string(&mut pid)?;
                    pid.trim().parse().ok().filter(|pid| *pid > 0).map(Some).ok_or_else(|| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "the service has not recorded its process ID",
                        )
                    })
                }
                Err(std::fs::TryLockError::Error(error)) => Err(error),
            }
        };
        match read() {
            Ok(pid) => Ok(pid),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("Could not check the background service's credentials. {error}")),
        }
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

    fn token(&self, protected: Option<i32>) -> Result<String> {
        let file = match (&self.protected_credentials, protected) {
            (Some(credentials), Some(_)) => credentials.directory.join("token"),
            _ => self.data.join("token"),
        };
        let token =
            std::fs::read_to_string(file).map_err(|e| format!("Could not read the background service's token: {e}"))?;
        let token = token.trim();
        if token.len() < 32 {
            return Err("The background service's token is not there yet.".into());
        }
        Ok(token.to_string())
    }

    fn wants_protected(&self) -> bool {
        self.protected_credentials
            .as_ref()
            .is_some_and(|credentials| credentials.wanted)
    }

    fn check_service_mode(&self) -> Result<Option<i32>> {
        let protected = self.protected_service_pid()?;
        if self.wants_protected() && protected.is_none() {
            return Err(LEGACY_SERVICE.into());
        }
        Ok(protected)
    }

    fn ready(&self) -> bool {
        self.running().is_some()
            && self.socket.exists()
            && self.check_service_mode().and_then(|pid| self.token(pid)).is_ok()
    }

    /// Starts the service unless one runs, and waits until it listens.
    pub async fn start(&self) -> Result<()> {
        if self.running().is_some() {
            self.check_service_mode()?;
        }
        if self.ready() {
            return Ok(());
        }
        if self.running().is_none() {
            self.spawn()?;
        }
        let started = Instant::now();
        while started.elapsed() < START_TIMEOUT {
            if self.ready() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        if self.running().is_some() {
            self.check_service_mode()?;
        }
        Err(format!(
            "The background service did not start{}",
            last_line(&self.log())
                .map(|line| format!(": {line}"))
                .unwrap_or_else(|| ".".into())
        ))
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

    async fn connect(&self) -> Result<tokio::net::UnixStream> {
        tokio::net::UnixStream::connect(&self.socket)
            .await
            .map_err(|e| format!("Could not reach the background service: {e}"))
    }
    fn credentials_for(&self, stream: &tokio::net::UnixStream) -> Result<(String, bool)> {
        let protected = self.check_service_mode()?;
        if let Some(pid) = protected
            && stream.peer_cred().ok().and_then(|peer| peer.pid()) != Some(pid)
        {
            return Err(
                "Nexus could not verify the background service. Wait for it to restart, then try again.".into(),
            );
        }
        Ok((self.token(protected)?, protected.is_some()))
    }
}

impl Link for LocalService {
    fn open(&self) -> BoxFuture<'_, Result<Opened>> {
        Box::pin(async move {
            let sign_in = (self.sign_in)().ok_or("Sign in to Nexus to run Code sessions.")?;
            self.start().await?;
            let stream = match self.connect().await {
                Ok(stream) => stream,
                // Running but not reachable (its socket was removed with the runtime folder): start it over.
                Err(error) => {
                    let protected = self.check_service_mode()?.is_some();
                    if protected && !self.wants_protected() {
                        return Err(error);
                    }
                    self.stop().await?;
                    self.start().await?;
                    self.connect().await?
                }
            };
            let (token, protected) = self.credentials_for(&stream)?;
            // A window with the sandbox off can use a protected service without replacing it.
            let version = if protected && !self.wants_protected() {
                None
            } else {
                self.version.clone()
            };
            Ok(Opened {
                stream: Box::new(stream),
                token,
                version,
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
        local.protected_credentials = Some(ProtectedCredentials {
            directory: temp.path().join("protected"),
            wanted,
        });
        (temp, local)
    }

    const LEGACY_TOKEN: &str = "legacy-token-fixture-legacy-token-fixture";
    const PROTECTED_TOKEN: &str = "protected-token-fixture-protected-token-fixture";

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
    async fn stale_legacy_files_do_not_block_a_protected_start() {
        let (_temp, local) = credentials_fixture(true);
        drop(hold_lock(&local.lock(), std::process::id()));
        drop(tokio::net::UnixListener::bind(&local.socket).expect("stale socket"));
        std::fs::write(local.data.join("token"), LEGACY_TOKEN).expect("stale token");

        let error = local.start().await.expect_err("the fixture has no service executable");
        assert!(error.starts_with("Could not start the background service"), "{error}");
    }

    #[tokio::test]
    async fn a_window_with_the_sandbox_off_uses_the_running_services_credentials() {
        let (_temp, local) = credentials_fixture(false);
        let pid = std::process::id();
        let _lock = hold_lock(&local.lock(), pid);
        let _listener = tokio::net::UnixListener::bind(&local.socket).expect("service listener");
        let dir = &local.protected_credentials.as_ref().expect("credentials").directory;
        std::fs::create_dir(dir).expect("protected folder");
        let marker = dir.join(nexus_workbench::agent_sandbox::DESKTOP_SERVICE_AUTH_LOCK);
        std::fs::write(dir.join("token"), PROTECTED_TOKEN).expect("protected token");
        std::fs::write(local.data.join("token"), LEGACY_TOKEN).expect("legacy token");

        let legacy = local.open().await.expect("attach to the legacy service");
        assert_eq!(legacy.token, LEGACY_TOKEN);
        assert_eq!(legacy.version, local.version);

        let _active = hold_lock(&marker, pid);
        let protected = local.open().await.expect("attach to the protected service");
        assert_eq!(protected.token, PROTECTED_TOKEN);
        assert_eq!(protected.version, None, "do not replace the protected service");
        assert_eq!(local.running(), Some(pid as i32));
    }

    #[tokio::test]
    async fn a_protected_connection_requires_the_service_process() {
        let (_temp, local) = credentials_fixture(true);
        let pid = std::process::id();
        let _lock = hold_lock(&local.lock(), pid);
        let _listener = tokio::net::UnixListener::bind(&local.socket).expect("listener");
        let dir = &local.protected_credentials.as_ref().expect("credentials").directory;
        std::fs::create_dir(dir).expect("protected folder");
        let marker = dir.join(nexus_workbench::agent_sandbox::DESKTOP_SERVICE_AUTH_LOCK);
        let _active = hold_lock(&marker, pid + 1);
        std::fs::write(dir.join("token"), PROTECTED_TOKEN).expect("protected token");

        let error = local
            .open()
            .await
            .err()
            .expect("the socket peer must match the protected service");
        assert!(error.contains("could not verify the background service"));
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
