//! The desktop app's own background service: the same host as on a server, run on this computer so Code
//! sessions keep running when the app quits or crashes. The app starts it detached (`nexus-desktop service …`, or
//! `nexus-host local …` in the tests) and reaches it as it reaches a server's host, through nexus-remote's `local`
//! module, over a Unix socket only this person can open (a loopback port on Windows), with the token in the
//! service's folder.
//!
//! What differs from a server:
//!
//! - Its folder is the app's data folder, so it opens the app's own event log (`workbench.sqlite3`), plan accounts
//!   and attachments. The app opens none of them while the service runs its sessions.
//! - The app hands it the app's Gateway sign-in in each hello, and again when the person signs in to another
//!   organization (`host_sign_in`); the token stays in memory. With no app connected, the service reads the sign-in the
//!   app saved ([`crate::own_account`]).
//! - It stops by itself once no app has been connected and no session has been busy for a while, so a service whose app
//!   is gone (uninstalled, or the switch turned off while it was away) does not stay forever ([`crate::lifetime`]).
//! - Its agents get the built-in Nexus server, as the app's own do: the app's binary ([`Options::app_program`]) and
//!   the app's socket, which the service serves and passes on to the app ([`crate::app_relay`]).
//!
//! On Windows, which has no Unix socket here and no signals, it listens on a free loopback port written to
//! `run/host.port` (every connection still needs the token), and the app stops it with a `host_stop` request.
//!
//! On stop (SIGTERM or `host_stop` from the app, or the idle exit) it stops every agent as quitting the app does: their
//! whole process groups, so their MCP servers and shells end with them. A hangup is ignored: the service has no
//! terminal.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use nexus_desktop_core::settings_file::SettingsFile;
use tokio::sync::watch;

use crate::files::Paths;
use crate::server::Server;
use crate::{Listen, Mode, Shell};

/// Where the service's hooks come from: the app's binary sets it before [`main`] (its settings.json and policy). A server's host sets none, so its sessions run no hook.
static HOOKS: std::sync::OnceLock<Arc<dyn nexus_workbench::hooks::Source>> = std::sync::OnceLock::new();

/// Sets the service's hooks' source, once, before [`main`].
pub fn set_hooks(source: Arc<dyn nexus_workbench::hooks::Source>) {
    let _ = HOOKS.set(source);
}

pub(crate) fn hooks() -> Option<Arc<dyn nexus_workbench::hooks::Source>> {
    HOOKS.get().cloned()
}

/// The probe of the plans' logins and limits that the workbench's rotation reads ([`nexus_workbench::Host::plans`]).
pub type PlanProbe = Arc<dyn Fn() -> Vec<nexus_workbench::plans::PlanUsage> + Send + Sync>;

/// Where the service reads its plans. The app's binary sets it before [`main`], with the probe its Settings page runs.
/// Any other local engine reads the logins on this computer itself ([`crate::own_plans`]).
static PLANS: std::sync::OnceLock<PlanProbe> = std::sync::OnceLock::new();

/// Sets the service's plan probe, once, before [`main`].
pub fn set_plans(probe: PlanProbe) {
    let _ = PLANS.set(probe);
}

pub(crate) fn plans() -> Option<PlanProbe> {
    // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
    std::sync::OnceLock::get(&PLANS).cloned()
}

static SUBSESSIONS: std::sync::OnceLock<fn() -> nexus_workbench::Subsessions> = std::sync::OnceLock::new();

/// Supplies the local service with the desktop's saved subsession switch and limits, including when it starts before
/// a window opens.
pub fn set_subsessions_source(source: fn() -> nexus_workbench::Subsessions) {
    let _ = SUBSESSIONS.set(source);
}

pub(crate) fn subsessions() -> Option<nexus_workbench::Subsessions> {
    match std::sync::OnceLock::get(&SUBSESSIONS) {
        Some(read) => Some(read()),
        None => settings().map(|settings| settings.load().subsessions()),
    }
}

static DESKTOP_SECRETS: std::sync::OnceLock<fn(&std::path::Path) -> PathBuf> = std::sync::OnceLock::new();

/// The desktop binary supplies the same location its launch hook uses.
pub fn set_desktop_secrets(source: fn(&std::path::Path) -> PathBuf) {
    let _ = DESKTOP_SECRETS.set(source);
}

pub(crate) fn desktop_secrets(data: &std::path::Path) -> Option<PathBuf> {
    DESKTOP_SECRETS.get().map(|read| read(data))
}

#[cfg(unix)]
type CredentialsDirectory = fn(&std::path::Path) -> Result<Option<nexus_workbench::desktop_service::Prepared>, String>;
#[cfg(unix)]
static DESKTOP_CREDENTIALS: std::sync::OnceLock<CredentialsDirectory> = std::sync::OnceLock::new();

/// The Desktop binary selects its service credentials and listener.
#[cfg(unix)]
pub fn set_desktop_credentials(source: CredentialsDirectory) {
    let _ = DESKTOP_CREDENTIALS.set(source);
}

#[cfg(unix)]
pub(crate) fn desktop_credentials(
    data: &std::path::Path,
) -> Result<Option<nexus_workbench::desktop_service::Prepared>, String> {
    match DESKTOP_CREDENTIALS.get() {
        Some(source) => source(data),
        None => Ok(None),
    }
}

/// How long the service waits with no app and nothing busy before it stops, unless the app says otherwise.
pub const IDLE_EXIT: Duration = Duration::from_secs(15 * 60);

/// What the app tells its service on the command line.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// The app's data folder: the token, the lock, the event log.
    pub data: PathBuf,
    /// Where it listens.
    pub socket: PathBuf,
    /// The app's worktree and review folders (Settings, Worktrees); None: `~/nexus-worktrees` and `~/nexus-reviews`.
    pub worktrees: Option<PathBuf>,
    pub reviews: Option<PathBuf>,
    pub idle_exit: Duration,
    /// The app's own binary, which serves the built-in Nexus server with `--mcp` ([`crate::app_relay`]). None: the
    /// agents get no built-in server.
    pub app_program: Option<PathBuf>,
    /// The settings that the apps on this computer share (`settings.json`). None: those the binary set, if any.
    pub settings: Option<PathBuf>,
    /// The Gateway whose saved sign-in the service may use while no app is connected ([`crate::saved_sign_in`]). None:
    /// it waits for an app's.
    pub saved_sign_in: Option<String>,
    /// More folders the agent sandbox closes, with everything in them: where the app that starts this engine keeps its
    /// own sign-in ([`crate::person_sandbox`]).
    pub closed: Vec<PathBuf>,
    /// Linux: that app keeps a sign-in in the Secret Service. An agent in the sandbox then does not start when the
    /// session bus cannot be closed.
    pub secret_service: bool,
}

impl Options {
    /// The flags, as [`Options::from_args`] reads them.
    pub fn to_args(&self) -> Vec<String> {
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
            ("--settings", &self.settings),
        ] {
            if let Some(dir) = dir {
                args.push(flag.to_string());
                args.push(dir.to_string_lossy().into_owned());
            }
        }
        if let Some(gateway) = &self.saved_sign_in {
            args.extend(["--saved-sign-in".to_string(), gateway.clone()]);
        }
        for dir in &self.closed {
            args.extend(["--close".to_string(), dir.to_string_lossy().into_owned()]);
        }
        if self.secret_service {
            args.push("--secret-service".to_string());
        }
        args
    }

    pub fn from_args(args: &[String]) -> Result<Options, String> {
        let flag = |name: &str| {
            args.iter()
                .position(|arg| arg == name)
                .and_then(|at| args.get(at + 1))
                .filter(|value| !value.is_empty())
                .cloned()
        };
        let data = flag("--data").ok_or("Say where the app's data is: --data <folder>.")?;
        let socket = flag("--socket").ok_or("Say where to listen: --socket <path>.")?;
        let idle_exit = match flag("--idle-exit") {
            Some(secs) => Duration::from_secs(secs.parse().map_err(|_| format!("Not a number of seconds: {secs}"))?),
            None => IDLE_EXIT,
        };
        let options = Options {
            data: PathBuf::from(data),
            socket: PathBuf::from(socket),
            worktrees: flag("--worktrees").map(PathBuf::from),
            reviews: flag("--reviews").map(PathBuf::from),
            idle_exit,
            app_program: flag("--app-program").map(PathBuf::from),
            settings: flag("--settings").map(PathBuf::from),
            saved_sign_in: flag("--saved-sign-in"),
            closed: args
                .windows(2)
                .filter(|pair| pair[0] == "--close")
                .map(|pair| PathBuf::from(&pair[1]))
                .collect(),
            secret_service: args.iter().any(|arg| arg == "--secret-service"),
        };
        if options.saved_sign_in.is_some() && options.settings.is_none() {
            return Err("Name the settings too: --settings <file>. The saved sign-in is kept with them.".into());
        }
        options.check_closed(nexus_desktop_core::agent_sandbox::enabled())?;
        Ok(options)
    }

    /// The folder that the engine closes because of `--settings`: on Linux and Windows the values of the person's MCP
    /// servers are in a file beside the settings ([`crate::own_mcp::vault`]). A Mac keeps them in its Keychain.
    pub(crate) fn settings_folder(&self) -> Option<&Path> {
        let folder = self.settings.as_deref().and_then(Path::parent);
        folder.filter(|_| crate::own_mcp::beside_settings())
    }

    /// A closed folder must not hold a folder that the agents work in: its worktrees and attachments would be gone.
    /// Without the agent sandbox, the settings can be anywhere.
    fn check_closed(&self, sandbox: bool) -> Result<(), String> {
        let settings = self.settings_folder().filter(|_| sandbox);
        for closed in self.closed.iter().map(PathBuf::as_path).chain(settings) {
            if !closed.is_absolute() {
                return Err(format!(
                    "Name this folder in full, from the root: {}.",
                    closed.display()
                ));
            }
            let used = [Some(&self.data), self.worktrees.as_ref(), self.reviews.as_ref()];
            if let Some(used) = used.into_iter().flatten().find(|used| used.starts_with(closed)) {
                return Err(format!(
                    "Agents use {}, so {} cannot be closed. Keep the sign-in and the settings in a folder of their own.",
                    used.display(),
                    closed.display()
                ));
            }
        }
        Ok(())
    }

    /// The service's files: everything in the app's data folder but the socket.
    pub fn paths(&self) -> Paths {
        Paths {
            dir: self.data.clone(),
            socket_at: Some(self.socket.clone()),
        }
    }
}

/// Whether work holds the machine ([`nexus_workbench::lease`]): a turn, one that waits for the person too, or work
/// left past it, or an agent's sign-in, which waits for the person in the browser, or a turn of an agent of the
/// person's own. The service's stop would end it.
fn busy(server: &Server) -> bool {
    server.api.workbench().lease().held() || server.hub.agents.signs_in() || crate::lifetime::stays(server) || {
        let own = server.local.as_ref().and_then(|host| host.custom_agents());
        own.is_some_and(|agents| agents.works(server.api.workbench()))
    }
}

/// Sends `quit` once no client has been connected and no session busy for `limit`, or at once when the app asks
/// (`host_stop`, [`crate::server::Hub::ask_stop`]).
pub async fn exit_when_idle(server: Arc<Server>, limit: Duration, quit: watch::Sender<bool>) {
    let tick = (limit / 4).clamp(Duration::from_millis(100), Duration::from_secs(15));
    let mut idle_since = tokio::time::Instant::now();
    loop {
        tokio::select! {
            _ = tokio::time::sleep(tick) => {}
            // The app's own stop, as SIGTERM on Unix: it ends the service whatever the rules below say, through the
            // same `quit` as the idle exit, so its agents stop as on any stop.
            _ = server.hub.stop_asked() => {
                eprintln!("nexus-host: the app asked the service to stop.");
                let _ = quit.send(true);
                return;
            }
        }
        if server.hub.clients() + server.hub.v2.connected() > 0 || busy(&server) {
            idle_since = tokio::time::Instant::now();
        } else if idle_since.elapsed() >= crate::lifetime::wait(&server, limit) && crate::lifetime::close(&server) {
            eprintln!(
                "nexus-host: no app and nothing running for {}s; stopping.",
                idle_since.elapsed().as_secs()
            );
            let _ = quit.send(true);
            return;
        }
    }
}

/// The service, until SIGTERM or SIGINT (Ctrl+C on Windows), `host_stop` or its idle exit: `nexus-desktop service <flags>`, `nexus-host local
/// <flags>`. Returns the process's exit code.
pub fn main(args: &[String]) -> i32 {
    let options = match Options::from_args(args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}");
            return 2;
        }
    };
    if let Some(path) = options.settings.clone()
        && let Err(error) = follow_settings(path)
    {
        eprintln!("{error}");
        return 1;
    }
    if let (Some(gateway), Some(settings)) = (&options.saved_sign_in, settings()) {
        crate::saved_sign_in::serve(gateway, settings.clone(), options.app_program.clone());
    }
    crate::person_sandbox::apply(&options);
    crate::own_plans::serve(options.paths().accounts());
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let served = runtime.block_on(async move {
        let (stop, stopped) = watch::channel(false);
        nexus_task::spawn(async move {
            #[cfg(unix)]
            {
                use tokio::signal::unix::{SignalKind, signal};
                let (Ok(mut term), Ok(mut int), Ok(mut hup)) = (
                    signal(SignalKind::terminate()),
                    signal(SignalKind::interrupt()),
                    signal(SignalKind::hangup()),
                ) else {
                    return;
                };
                loop {
                    tokio::select! {
                        _ = term.recv() => break,
                        _ = int.recv() => break,
                        // No terminal to hang up: the app that started it closing is not a reason to stop.
                        _ = hup.recv() => continue,
                    }
                }
            }
            // Windows has no SIGTERM: Ctrl+C (or Ctrl+Break) in its console stops it.
            #[cfg(not(unix))]
            let _ = tokio::signal::ctrl_c().await;
            let _ = stop.send(true);
        });
        let home = nexus_client::config::home_dir(&|name| std::env::var(name).ok());
        let paths = options.paths();
        crate::serve_as(
            Mode::Local(Box::new(options)),
            paths,
            home,
            Listen::Socket,
            stopped,
            Shell::Login,
            |listening| match listening {
                crate::Listening::Socket(path) => {
                    eprintln!("nexus-host: the app's service listens on {}", path.display())
                }
                crate::Listening::Port(port) => eprintln!("nexus-host: the app's service listens on 127.0.0.1:{port}"),
            },
        )
        .await
    });
    match served {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("nexus-host: {error}");
            1
        }
    }
}

/// How the service signs in with no app connected: the app's binary sets it before [`main`]. A server's host sets none.
static OWN_ACCOUNT: std::sync::OnceLock<Arc<dyn crate::own_account::Source>> = std::sync::OnceLock::new();

/// Sets the source of the service's own sign-in, once, before [`main`].
pub fn set_own_account(source: Arc<dyn crate::own_account::Source>) {
    let _ = OWN_ACCOUNT.set(source);
}

pub(crate) fn own_account() -> Option<Arc<dyn crate::own_account::Source>> {
    OWN_ACCOUNT.get().cloned()
}

/// The settings that the service shares with the app: the app's binary sets them before [`main`], and any other app
/// names them with `--settings`. Without them the service watches no pull request, and offers no `engineSettings`.
static SETTINGS: std::sync::OnceLock<SettingsFile> = std::sync::OnceLock::new();

/// Sets the settings that the service reads and changes, once, before [`main`].
pub fn set_settings(settings: SettingsFile) {
    let _ = SETTINGS.set(settings);
}

pub(crate) fn settings() -> Option<&'static SettingsFile> {
    // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
    std::sync::OnceLock::get(&SETTINGS)
}

/// Where the values of the person's MCP servers are, when the service keeps their list itself ([`crate::own_mcp`]).
static SECRETS: std::sync::OnceLock<nexus_desktop_core::secrets::Vault> = std::sync::OnceLock::new();

pub(crate) fn secrets() -> Option<&'static nexus_desktop_core::secrets::Vault> {
    // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
    std::sync::OnceLock::get(&SECRETS)
}

/// Runs the service with the settings at `path`, for an app whose binary set nothing: subsessions, hooks and MCP servers
/// come from there, as with the Nexus app's own, and so does Antigravity's switch ([`crate::person_sandbox`]).
fn follow_settings(path: PathBuf) -> Result<(), String> {
    let vault = crate::own_mcp::vault(&path)?;
    set_hooks(Arc::new(nexus_desktop_core::hooks::FromSettings {
        path: path.clone(),
        notifier: None,
    }));
    let _ = SECRETS.set(vault);
    set_settings(SettingsFile { path });
    Ok(())
}

/// Settings › Agents › Antigravity's Sandbox switch, from the shared settings.json. The app's binary sets
/// its reader before [`main`], which otherwise sets its own ([`crate::person_sandbox`]). The service asks each time agy
/// starts, as the app does. A server's host sets no reader.
static ANTIGRAVITY_SANDBOX: std::sync::OnceLock<Arc<dyn Fn() -> bool + Send + Sync>> = std::sync::OnceLock::new();

/// Sets how the service reads the Antigravity Sandbox switch, once, before [`main`].
pub fn set_antigravity_sandbox(read: Arc<dyn Fn() -> bool + Send + Sync>) {
    let _ = ANTIGRAVITY_SANDBOX.set(read);
}

/// The Antigravity Sandbox switch now; off on a server, which has no reader.
pub(crate) fn antigravity_sandbox() -> bool {
    // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
    std::sync::OnceLock::get(&ANTIGRAVITY_SANDBOX).is_some_and(|read| read())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_flags_go_and_come_back() {
        let options = Options {
            data: "/d/x y".into(),
            socket: "/run/user/1/nexus/s.sock".into(),
            worktrees: Some("/w".into()),
            reviews: None,
            idle_exit: Duration::from_secs(90),
            app_program: Some("/Applications/Nexus.app/Contents/MacOS/nexus-desktop".into()),
            settings: Some("/c/settings.json".into()),
            saved_sign_in: Some("https://gateway.test".into()),
            closed: vec![
                std::env::temp_dir().join("sign-in"),
                std::env::temp_dir().join("browser"),
            ],
            secret_service: true,
        };
        assert_eq!(Options::from_args(&options.to_args()), Ok(options.clone()));
        let paths = options.paths();
        assert_eq!(paths.store(), PathBuf::from("/d/x y/workbench.sqlite3"));
        assert_eq!(paths.socket(), PathBuf::from("/run/user/1/nexus/s.sock"));
        assert_eq!(paths.lock(), PathBuf::from("/d/x y/run/host.lock"));
        let bare = Options::from_args(&["--data".into(), "/d".into(), "--socket".into(), "/s".into()]);
        assert_eq!(bare.map(|o| o.idle_exit), Ok(IDLE_EXIT));
        assert!(Options::from_args(&["--data".into(), "/d".into()]).is_err());
        let no_settings = [
            "--data",
            "/d",
            "--socket",
            "/s",
            "--saved-sign-in",
            "https://gateway.test",
        ];
        assert!(Options::from_args(&no_settings.map(String::from)).is_err());
    }

    #[test]
    fn a_folder_that_agents_use_cannot_be_closed() {
        let app = std::env::temp_dir().join("app");
        let text = |path: PathBuf| path.to_string_lossy().into_owned();
        let with = |closed: String| {
            let data = text(app.join("engine"));
            let args = ["--data", &data, "--socket", "/s", "--close", &closed].map(String::from);
            Options::from_args(&args)
        };
        assert!(with(text(app.join("sign-in"))).is_ok());
        assert!(with(text(app.clone())).is_err(), "it holds the data folder");
        assert!(with("sign-in".into()).is_err(), "not a full path");
        let mut options = with(text(app.join("sign-in"))).expect("options");
        options.settings = Some(app.join("config/settings.json"));
        assert_eq!(options.check_closed(true), Ok(()));
        // Only Linux keeps secrets beside the settings, and only the sandbox closes them.
        options.settings = Some(app.join("settings.json"));
        assert_eq!(options.check_closed(true).is_err(), cfg!(target_os = "linux"));
        assert_eq!(options.check_closed(false), Ok(()));
    }
}
