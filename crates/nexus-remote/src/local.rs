//! The app's own background service on this computer: `nexus-host` run from the app's own binary, so Code
//! sessions keep running when the app quits or crashes (nexus-host's src/local.rs is the other side). A
//! [`LocalService`] is a [`Link`]: a [`crate::machine::Remote`] over it reconnects, catches up from the event log and
//! replaces a service of another version once it is idle, exactly as for a server.
//!
//! - **Started detached.** Its own process group (on Windows also no console window), standard input and output
//!   closed, its errors in `service.log` in the app's data folder. It is not the app's child for long: when the app
//!   quits or crashes it keeps running.
//! - **Reached only by this person.** A Unix socket (0600, in a 0700 folder), and the token in the service's folder
//!   (0600) in the hello. On Windows a named pipe that refuses remote clients, its name in `run/host.pipe` (an older
//!   service's loopback port in `run/host.port`), and the token in the hello is what keeps other users out: the pipe's
//!   default ACL lets other local accounts open it to read.
//! - **Signed in by the app.** Each hello carries the app's Gateway sign-in; with none (signed out) no service starts.
//! - **Stopped with its agents.** SIGTERM on Unix, a `host_stop` request over a connection of its own on Windows (no
//!   signals there): the service stops every agent's whole process group, as quitting the app does, then lets go of
//!   its lock. One that has not after a minute is killed; on Windows only while its pid file's process still holds the
//!   lock and runs the service's binary.
//!
//! The store keeps `run/host.lock` (held while it runs, with its process id, which Windows keeps unreadable while the
//! lock is held), `run/host.pid` and `workbench.sqlite3`, and on Windows `run/host.pipe`. With the sandbox off, it
//! also keeps the token. With the sandbox on (macOS and Linux), Desktop keeps the token and socket under its closed
//! `~/.nexus` folder.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use serde_json::Value;

use crate::machine::{Link, Opened};
use crate::{Duplex, Result};

/// How long a new service has to start listening.
const START_TIMEOUT: Duration = Duration::from_secs(20);

/// How long a stopping service has to stop its agents before it is killed.
const STOP_TIMEOUT: Duration = Duration::from_secs(60);

/// The log is started over once it is this big.
const LOG_LIMIT: u64 = 1 << 20;

/// The call that stops the app's own service on Windows, which has no SIGTERM (nexus-host's `Server::stop_service`).
pub const STOP_CALL: &str = "host_stop";

/// The call that runs one of the app's outside sessions tools on its own service, for the `nexus` CLI while the app is
/// closed: `{ "name", "arguments" }`, answered with the tool's structured result (nexus-host's
/// `Server::sessions_tool`). The CLI names it as a literal: it links neither crate.
pub const SESSIONS_TOOL_CALL: &str = "host_sessions_tool";

/// The app's Gateway sign-in now, as the service takes it (`{ gateway, token, scope }`); None when signed out.
pub type SignIn = Arc<dyn Fn() -> Option<Value> + Send + Sync>;

#[cfg(unix)]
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
#[cfg(unix)]
#[derive(Clone)]
pub struct ProtectedCredentials {
    pub paths: nexus_workbench::desktop_service::ProtectedPaths,
    pub wanted: bool,
}

/// Windows has no protected credentials: its service keeps the token in the app's data folder.
#[cfg(not(unix))]
#[derive(Clone)]
pub enum ProtectedCredentials {}

impl LocalService {
    fn lock(&self) -> PathBuf {
        self.data.join("run").join("host.lock")
    }

    /// Where an older Windows service writes its loopback port (nexus-host's `Paths::port`).
    #[cfg(not(unix))]
    fn port_path(&self) -> PathBuf {
        self.data.join("run").join("host.port")
    }

    /// Where a Windows service writes its named pipe's name (nexus-host's `Paths::pipe`).
    #[cfg(not(unix))]
    fn pipe_path(&self) -> PathBuf {
        self.data.join("run").join("host.pipe")
    }

    /// Where the service writes its process id while it holds its lock (nexus-host's `Paths::pid`).
    #[cfg_attr(not(windows), allow(dead_code))]
    fn pid_path(&self) -> PathBuf {
        self.data.join("run").join("host.pid")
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

    /// Whether a service runs: it holds its lock.
    pub fn is_running(&self) -> bool {
        held(&self.lock())
    }

    /// The running service's process id; None when none runs, and always on Windows, where the held lock keeps the
    /// file unreadable (use [`LocalService::is_running`] there).
    pub fn running(&self) -> Option<i32> {
        self.is_running().then(|| {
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

    #[cfg(unix)]
    fn wanted_protection(&self) -> Option<&nexus_workbench::desktop_service::ProtectedPaths> {
        self.protected_credentials
            .as_ref()
            .filter(|credentials| credentials.wanted)
            .map(|credentials| &credentials.paths)
    }

    /// Whether this window wants a service with protected credentials (never on Windows).
    fn wants_protection(&self) -> bool {
        #[cfg(unix)]
        {
            self.wanted_protection().is_some()
        }
        #[cfg(not(unix))]
        {
            false
        }
    }

    /// Where a Windows service says it listens: its named pipe, or an older service's loopback port. None: not yet.
    #[cfg(not(unix))]
    fn endpoint(&self) -> Option<Endpoint> {
        pipe_name(&self.pipe_path())
            .map(Endpoint::Pipe)
            .or_else(|| port(&self.port_path()).map(Endpoint::Port))
    }

    #[cfg(unix)]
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

    /// Windows: a running service is ready once it wrote its pipe name (or an older one its port) and its token. The
    /// lock, not the process id in it (unreadable while held), says whether it runs.
    #[cfg(not(unix))]
    fn observe(&self) -> Result<Availability> {
        if !self.is_running() {
            return Ok(Availability::Waiting);
        }
        let Some(endpoint) = self.endpoint() else {
            return Ok(Availability::Waiting);
        };
        match self.legacy_token() {
            Ok(token) => Ok(Availability::Ready(SocketAccess { endpoint, token })),
            Err(_) => Ok(Availability::Waiting),
        }
    }

    /// Starts the service unless one runs, and waits until it listens.
    pub async fn start(&self) -> Result<()> {
        self.start_and_locate().await.map(drop)
    }

    async fn start_and_locate(&self) -> Result<SocketAccess> {
        #[cfg(unix)]
        if let Some(paths) = self.wanted_protection() {
            paths.socket()?;
        }
        let local = self.clone();
        nexus_task::spawn_blocking(move || {
            if !local.is_running() {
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
        create_data(&self.data)?;
        let log = open_log(&self.log())?;
        // No console window on Windows (`process::command`).
        let mut command = nexus_workbench::process::command(&self.program);
        command
            .args(&self.command)
            .args(self.flags())
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(log);
        let mut child =
            spawn_detached(&mut command).map_err(|e| format!("Could not start the background service: {e}"))?;
        // Reaped when it ends while the app still runs; after the app is gone, the system reaps it.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    /// Stops the running service and waits for it: its agents, their MCP servers and shells end first. True when one
    /// ran.
    pub async fn stop(&self) -> Result<bool> {
        let pid = self.running();
        if !self.ask_to_stop(pid).await? {
            return Ok(false);
        }
        let started = Instant::now();
        while started.elapsed() < STOP_TIMEOUT {
            if !held(&self.lock()) {
                return Ok(true);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err(force_stop(self, pid).await)
    }

    /// Asks the running service (`pid`, its process id) to stop: SIGTERM. False when none runs.
    #[cfg(unix)]
    async fn ask_to_stop(&self, pid: Option<i32>) -> Result<bool> {
        use nix::sys::signal::{Signal, kill};
        use nix::unistd::Pid;
        let Some(pid) = pid.filter(|pid| *pid > 0) else {
            return Ok(false);
        };
        kill(Pid::from_raw(pid), Signal::SIGTERM)
            .map_err(|e| format!("Could not stop the background service ({pid}): {e}"))?;
        Ok(true)
    }

    /// Asks the running service to stop: Windows has no SIGTERM, so a `host_stop` request over a connection of its
    /// own, with the token. False when none runs.
    #[cfg(not(unix))]
    async fn ask_to_stop(&self, _pid: Option<i32>) -> Result<bool> {
        if !self.is_running() {
            return Ok(false);
        }
        let failed = |e: String| format!("Could not stop the background service: {e}");
        let endpoint = self
            .endpoint()
            .ok_or_else(|| failed("it has not said where it listens yet.".into()))?;
        let token = self.legacy_token().map_err(failed)?;
        let access = SocketAccess { endpoint, token };
        let stream = access
            .connect()
            .await
            .map_err(|e| failed(format!("Could not reach it: {e}")))?;
        let (connection, _, _) = crate::client::open(stream, &access.token, None)
            .await
            .map_err(|e| failed(e.to_string()))?;
        // The service may close the connection before its answer leaves: only a refusal is an error.
        let asked = connection.call(STOP_CALL, Value::Null).await;
        connection.close();
        match asked {
            Err(crate::CallError::Refused(error)) => Err(failed(error)),
            _ => Ok(true),
        }
    }

    /// End a sign-in's service and wait for the store lock. Leave a slow service running for Retry.
    pub async fn stop_for_sign_out(&self) -> Result<()> {
        self.wait_for_sign_out(STOP_TIMEOUT).await
    }

    async fn wait_for_sign_out(&self, timeout: Duration) -> Result<()> {
        let lock = self.lock();
        if !held(&lock) {
            return Ok(());
        }
        if let Err(error) = self.ask_to_stop(self.running()).await
            && held(&lock)
        {
            return Err(error);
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

/// Where a Windows service listens: its named pipe, or an older service's loopback port.
#[cfg(not(unix))]
enum Endpoint {
    Pipe(String),
    Port(u16),
}

/// Where a ready service listens, and its token: its socket, or on Windows its named pipe (an older service's loopback
/// port).
struct SocketAccess {
    #[cfg(unix)]
    socket: PathBuf,
    #[cfg(not(unix))]
    endpoint: Endpoint,
    token: String,
}

impl SocketAccess {
    /// A stream to the service. An older Windows service wrote no pipe name, only its loopback port: the app still
    /// reaches it, to replace it.
    async fn connect(&self) -> std::io::Result<Box<dyn Duplex>> {
        #[cfg(unix)]
        let stream: Box<dyn Duplex> = Box::new(tokio::net::UnixStream::connect(&self.socket).await?);
        #[cfg(not(unix))]
        let stream: Box<dyn Duplex> = match &self.endpoint {
            Endpoint::Pipe(name) => Box::new(open_pipe(name).await?),
            Endpoint::Port(port) => Box::new(tokio::net::TcpStream::connect(("127.0.0.1", *port)).await?),
        };
        Ok(stream)
    }
}

enum Availability {
    Waiting,
    #[cfg(unix)]
    Mismatch(&'static str),
    Ready(SocketAccess),
}

async fn wait_for_access<F, Fut>(mut observe: F) -> Result<Option<SocketAccess>>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<Availability>> + Send,
{
    let started = tokio::time::Instant::now();
    #[cfg(unix)]
    let mut mismatch = None;
    while started.elapsed() < START_TIMEOUT {
        match observe().await? {
            Availability::Ready(access) => return Ok(Some(access)),
            #[cfg(unix)]
            Availability::Mismatch(error) => {
                let since = mismatch.get_or_insert_with(tokio::time::Instant::now);
                if since.elapsed() >= MODE_GRACE {
                    return Err(error.into());
                }
            }
            Availability::Waiting => {
                #[cfg(unix)]
                {
                    mismatch = None;
                }
            }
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
            let stream = match access.connect().await {
                Ok(stream) => stream,
                // Only the legacy connection keeps its existing automatic recovery (a Unix socket removed with the
                // runtime folder, a Windows port gone stale): start it over.
                Err(_) if !self.wants_protection() => {
                    #[cfg(unix)]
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
                    access
                        .connect()
                        .await
                        .map_err(|error| format!("Could not reach the background service: {error}"))?
                }
                Err(error) => return Err(format!("Could not reach the protected background service: {error}")),
            };
            Ok(Opened {
                stream,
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

/// The service's loopback port, as its port file says; None when there is none (yet). Windows only.
#[cfg_attr(unix, allow(dead_code))]
fn port(path: &Path) -> Option<u16> {
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse()
        .ok()
        .filter(|port| *port > 0)
}

/// The service's named pipe, as its pipe file says; None when there is none (yet). Windows only.
#[cfg_attr(unix, allow(dead_code))]
fn pipe_name(path: &Path) -> Option<String> {
    let name = std::fs::read_to_string(path).ok()?;
    let name = name.trim();
    name.starts_with(r"\\.\pipe\").then(|| name.to_string())
}

/// Opens the named pipe `name`, waiting a moment while every instance is taken.
#[cfg(windows)]
async fn open_pipe(name: &str) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    const PIPE_BUSY: i32 = 231;
    let mut tries = 0;
    loop {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(name) {
            Err(error) if error.raw_os_error() == Some(PIPE_BUSY) && tries < 50 => tries += 1,
            opened => return opened,
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The process id in the service's pid file; None when there is none.
#[cfg_attr(not(windows), allow(dead_code))]
fn read_pid(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse()
        .ok()
        .filter(|pid| *pid > 0)
}

/// The image name of process `pid` in `tasklist /FO CSV /NH`'s `output` (`"name.exe","pid",…`).
#[cfg_attr(not(windows), allow(dead_code))]
fn image_in_tasklist(output: &str, pid: u32) -> Option<String> {
    output.lines().find_map(|line| {
        let mut fields = line.trim().split("\",\"");
        let image = fields.next()?.strip_prefix('"')?;
        (fields.next()?.trim_matches('"') == pid.to_string()).then(|| image.to_string())
    })
}

/// Whether `image`, a running process's image name, is `program`'s. Windows file names are case-insensitive.
#[cfg_attr(not(windows), allow(dead_code))]
fn runs_program(image: Option<&str>, program: &Path) -> bool {
    let wanted = program.file_name().map(|name| name.to_string_lossy().to_lowercase());
    image.is_some_and(|image| Some(image.to_lowercase()) == wanted)
}

/// Whether process `pid` still is the service: it holds the lock, and runs the service's binary. A dead service's id
/// may be someone else's process by now.
#[cfg(windows)]
fn still_the_service(service: &LocalService, pid: u32) -> bool {
    if !held(&service.lock()) {
        return false;
    }
    let listed = nexus_workbench::process::command("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    let image = listed
        .ok()
        .and_then(|out| image_in_tasklist(&String::from_utf8_lossy(&out.stdout), pid));
    runs_program(image.as_deref(), &service.program)
}

/// Starts `command` apart from the app: its own process group, so a Ctrl-C or a hangup meant for the app's terminal
/// does not reach it.
#[cfg(unix)]
fn spawn_detached(command: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt as _;
    command.process_group(0).spawn()
}

/// Starts `command` apart from the app: a process group of its own, and out of the app's job when the app runs in
/// one (a terminal's or a launcher's job may end its processes when it closes). A job that refuses to let it out
/// (access denied) leaves it in, as any other child.
#[cfg(windows)]
fn spawn_detached(command: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    const ACCESS_DENIED: i32 = 5;
    let flags = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
    match command.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
        Err(error) if error.raw_os_error() == Some(ACCESS_DENIED) => command.creation_flags(flags).spawn(),
        spawned => spawned,
    }
}

/// What the service's stop does when it has not let go of its lock after a minute: on Unix it is killed (SIGKILL).
#[cfg(unix)]
async fn force_stop(_service: &LocalService, pid: Option<i32>) -> String {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    let Some(pid) = pid else {
        return "The background service did not stop within a minute.".into();
    };
    let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
    tokio::time::sleep(Duration::from_millis(500)).await;
    format!("The background service ({pid}) did not stop within a minute and was killed.")
}

/// On Windows the lock does not say the process id: the pid file does. Its process (and what it started) is ended, but
/// only while it still is the service ([`still_the_service`]); else it is left alone, and the error says so.
#[cfg(windows)]
async fn force_stop(service: &LocalService, _pid: Option<i32>) -> String {
    let Some(pid) = read_pid(&service.pid_path()).filter(|pid| still_the_service(service, *pid)) else {
        return "The background service did not stop within a minute.".into();
    };
    let _ = nexus_workbench::process::command("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    tokio::time::sleep(Duration::from_millis(500)).await;
    format!("The background service ({pid}) did not stop within a minute and was killed.")
}

/// `service.log`, readable by this person only, started over once it is large. On Windows the user profile's
/// permissions keep the app's data folder to its person.
fn open_log(path: &Path) -> Result<std::fs::File> {
    let large = std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_LIMIT);
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(!large).write(true).truncate(large);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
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

    #[cfg(unix)]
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

    #[cfg(unix)]
    const LEGACY_TOKEN: &str = "legacy-token-fixture-legacy-token-fixture";

    #[cfg(unix)]
    fn hold_lock(path: &Path, pid: u32) -> std::fs::File {
        let file = std::fs::File::create(path).expect("lock file");
        file.lock().expect("hold service lock");
        std::fs::write(path, format!("{pid}\n")).expect("process ID");
        file
    }

    #[cfg(unix)]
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

    #[cfg(unix)]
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

    #[cfg(unix)]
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

    #[cfg(unix)]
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

    #[test]
    fn reads_the_port_a_windows_service_wrote() {
        let dir = std::env::temp_dir().join(format!("nexus-remote-port-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("test folder");
        let file = dir.join("host.port");
        assert_eq!(port(&file), None, "no port file yet");
        for (written, read) in [("4242\n", Some(4242)), ("0\n", None), ("not a port", None)] {
            std::fs::write(&file, written).expect("port file");
            assert_eq!(port(&file), read, "{written:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_the_pipe_name_and_the_pid() {
        let dir = std::env::temp_dir().join(format!("nexus-remote-pipe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("test folder");
        let (pipe, pid) = (dir.join("host.pipe"), dir.join("host.pid"));
        assert_eq!((pipe_name(&pipe), read_pid(&pid)), (None, None), "no files yet");
        std::fs::write(&pipe, "\\\\.\\pipe\\nexus-host-ab-cd\n").expect("pipe file");
        assert_eq!(pipe_name(&pipe).as_deref(), Some(r"\\.\pipe\nexus-host-ab-cd"));
        std::fs::write(&pipe, "C:\\not\\a\\pipe\n").expect("pipe file");
        assert_eq!(pipe_name(&pipe), None);
        for (written, read) in [("4242\n", Some(4242)), ("0\n", None), ("nope", None)] {
            std::fs::write(&pid, written).expect("pid file");
            assert_eq!(read_pid(&pid), read, "{written:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_process_is_the_service_only_when_it_runs_its_binary() {
        let listed = "\"nexus-desktop.exe\",\"4242\",\"Console\",\"1\",\"80,000 K\"\r\n";
        assert_eq!(image_in_tasklist(listed, 4242).as_deref(), Some("nexus-desktop.exe"));
        assert_eq!(image_in_tasklist(listed, 42), None);
        assert_eq!(image_in_tasklist("INFO: No tasks are running.\r\n", 4242), None);
        let program = Path::new("C:/Program Files/Nexus/nexus-desktop.exe");
        assert!(runs_program(Some("Nexus-Desktop.EXE"), program));
        assert!(!runs_program(Some("notepad.exe"), program));
        assert!(!runs_program(None, program), "a process that is gone");
    }

    /// A stuck service is ended only while its pid file's process holds the lock and runs the service's binary: a
    /// reused pid running another program is left alone.
    #[cfg(windows)]
    #[tokio::test]
    async fn force_stop_ends_only_the_service() {
        let data = std::env::temp_dir().join(format!("nexus-remote-force-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("run")).expect("run folder");
        let ping = PathBuf::from(std::env::var("SystemRoot").expect("SystemRoot"))
            .join("System32")
            .join("PING.EXE");
        let mut stuck = std::process::Command::new(&ping)
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("a stand-in service");
        let mut local = service(data.clone());
        std::fs::write(local.pid_path(), format!("{}\n", stuck.id())).expect("pid file");
        let lock = std::fs::File::create(local.lock()).expect("lock file");

        // Its lock is not held: not the service.
        assert!(!still_the_service(&local, stuck.id()));
        lock.lock().expect("hold the lock");
        // Another binary under that pid: left alone.
        local.program = PathBuf::from("C:/Nexus/nexus-desktop.exe");
        assert!(!force_stop(&local, None).await.contains("killed"));
        assert!(stuck.try_wait().expect("wait").is_none(), "still running");
        // The service's binary, holding the lock: ended.
        local.program = ping;
        assert!(force_stop(&local, None).await.contains("was killed"));
        assert!(stuck.try_wait().expect("wait").is_some(), "ended");
        drop(lock);
        let _ = std::fs::remove_dir_all(data);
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
