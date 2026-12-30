//! Runs local coding agents and custom ACP agents in the sandbox from `nexus_desktop_core::agent_sandbox`.
//! The policy (what is closed, the Seatbelt profile, bubblewrap's arguments) lives there; this module applies it on
//! each system:
//!
//! - [`serve`] installs the workbench's hook ([`wrap`]) in each process that starts agents (Nexus for desktop, its
//!   background service, the engine of another app), and keeps that process's memory from agents ([`harden`]).
//! - [`launcher`], first in the `main` of each of those binaries, runs the Windows launcher when this process is one.
//! - macOS: the agent starts under `/usr/bin/sandbox-exec -p <profile>`.
//!   A custom ACP agent that starts `sandbox-exec` itself cannot apply a second Seatbelt profile.
//! - Linux: `bwrap` masks the bus and systemd paths in `$XDG_RUNTIME_DIR` and `/run/user/<uid>` that exist at launch.
//!   It prepares the closed Nexus folders and covers known session bus sockets and existing `~/.dbus`.
//!   The launch removes the D-Bus address and activation variables. Desktop refuses to launch if it uses the
//!   Secret Service and cannot cover a session bus address. The sandbox isolates SysV IPC and POSIX
//!   message queues. It leaves `/dev/shm` and memfd shared for Chromium, PipeWire, and Wayland. X11 MIT-SHM can fall
//!   back to the socket. The sandbox requires a separate process namespace and `/proc`. Desktop uses fixed system
//!   locations for bubblewrap. The executable and its directory must be root-owned and writable only by root.
//!   Root-owned sticky folders may be writable by other users further up the directory tree.
//! - Windows: the launcher starts after Desktop puts it in a Job Object. It closes the folders to restricted
//!   processes and starts itself on a restricted token ([`INNER`]). The agent joins the same job.
//!
//! Closing the bus stops bus notifications and keyring-backed credential helpers such as `git-credential-libsecret`
//! and `docker-credential-secretservice`. Use `GH_TOKEN` for `gh` or a file credential store for your tool.
//! Rootless Docker and Podman, display input, and localhost SSH sit outside this protection.
//!
//! Agent checks, sign-in, sign-out and updates use the same sandbox policy as sessions.
//! On Linux and macOS, agent checks leave every session's secrets folder closed.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

#[cfg(not(target_os = "linux"))]
use nexus_desktop_core::agent_sandbox::folders::check_reopened;
use nexus_desktop_core::agent_sandbox::folders::ensure_directory;
use nexus_desktop_core::agent_sandbox::{self as policy, Os, Plan, this_policy as classify};
use nexus_desktop_core::secrets::Vault;
use nexus_desktop_core::{service, settings};
use nexus_workbench::agent_sandbox::{Policy, Unavailable, Use};
use nexus_workbench::event::{SessionAgent, SessionKind};
use nexus_workbench::process::Spawn;

#[cfg(any(target_os = "macos", all(test, unix)))]
mod claude_settings;
#[cfg(all(test, any(target_os = "linux", target_os = "macos", windows)))]
mod cloud_approval_tests;
#[cfg(test)]
mod credential_cover_tests;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(all(test, target_os = "macos"))]
mod seatbelt_tests;
#[cfg(test)]
mod store_cover_tests;
#[cfg(all(test, unix))]
mod terminal_tests;
#[cfg(windows)]
mod windows_access;
#[cfg(windows)]
pub use windows_access::close_folders;

#[cfg(windows)]
use nexus_process_tree::restricted::LAUNCHER_ARG as OUTER;

/// Where things are on this computer. The app or the engine that starts agents says it ([`serve`]).
#[derive(Debug, Clone, Default)]
pub struct Places {
    pub home: Option<PathBuf>,
    /// The engine's data folder. Agents reach it: it has their worktrees and attachments.
    pub data: Option<PathBuf>,
    /// Linux: the config folder of Nexus for desktop, which has its sign-in.
    pub config: Option<PathBuf>,
    /// Windows: the folder of the sealed vault (`nexus_desktop_core::sealed_vault`).
    pub sealed: Option<PathBuf>,
    /// Linux: a sign-in is in the Secret Service, so an agent does not start when the session bus stays in reach.
    pub keyring: bool,
    /// More folders to close, with everything in them.
    pub closed: Vec<PathBuf>,
    /// Single files and sockets to close.
    pub files: Vec<PathBuf>,
}

/// The folders in Desktop's data folder `data` that hold credentials, closed on every system: each cloud machine's SSH
/// key and known hosts ([`nexus_credentials::machine_ssh_key`]).
pub fn desktop_closed_folders(data: &Path) -> Vec<PathBuf> {
    vec![data.join(nexus_credentials::machine_ssh_key::FOLDER)]
}

/// The session store in the data folder `data` ([`crate::files::Paths::store`]) and SQLite's files beside it, closed on
/// every system. It holds the schedules, their approvals and who turned each one on: only the app changes them, and
/// agents reach them through the app's tools.
pub fn store_files(data: &Path) -> Vec<PathBuf> {
    let store = crate::files::Paths::at(data.to_path_buf()).store();
    let beside = |suffix: &str| {
        let mut name = store.clone().into_os_string();
        name.push(suffix);
        PathBuf::from(name)
    };
    vec![store.clone(), beside("-wal"), beside("-shm")]
}

/// The token, grants and socket of Nexus for desktop's background service, whose data folder is `data`. On Windows the
/// service listens on a port, and only the token opens it.
pub fn desktop_service_files(data: &Path) -> Vec<PathBuf> {
    let mut files = ["token", "outside-access.json"].map(|name| data.join(name)).to_vec();
    if !cfg!(unix) {
        return files;
    }
    // The allowed sessions socket shares these directories with the service socket.
    let fallback = service::socket(settings::APP_IDENTIFIER, data, None);
    let current = service::socket_here(settings::APP_IDENTIFIER, data);
    if current != fallback {
        files.push(current);
    }
    files.push(fallback);
    files
}

type Find = Box<dyn Fn() -> Places + Send + Sync>;
static PLACES: OnceLock<Find> = OnceLock::new();

#[cfg(not(test))]
fn places() -> Places {
    PLACES.get().map(|find| find()).unwrap_or_default()
}

/// In a test, a folder of this process: no test reads or changes the person's own files.
#[cfg(test)]
fn places() -> Places {
    let root = Path::new(env!("OUT_DIR"))
        .join("test-folders")
        .join(std::process::id().to_string());
    Places {
        home: std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from),
        data: Some(root.join("data")),
        config: Some(root.join("config")),
        ..Places::default()
    }
}

/// The restricted launcher's first argument: start the agent, wait for it, exit with its code.
pub const INNER: &str = "--nexus-agent-sandbox-run";

fn store_secrets(root: &Path) -> PathBuf {
    match places().data {
        Some(data) => nexus_workbench::secret_files::store_base(root, &data),
        None => root.to_owned(),
    }
}

/// This computer's plan before reopening the launching session's folders.
pub fn plan_with_install(home: &Path, install: Option<&Path>) -> Plan {
    let places = places();
    #[cfg(target_os = "linux")]
    let config = places.config.clone();
    let env = |name: &str| {
        #[cfg(target_os = "linux")]
        if name == "XDG_CONFIG_HOME" {
            return config.as_deref()?.parent()?.to_str().map(str::to_owned);
        }
        std::env::var(name).ok().filter(|value| !value.is_empty())
    };
    #[cfg(target_os = "linux")]
    let (linux_uid, keyring) = (
        Some(nix::unistd::geteuid().as_raw()),
        nexus_desktop_core::secrets::linux_keyring_on() || places.keyring,
    );
    #[cfg(not(target_os = "linux"))]
    let (linux_uid, keyring) = (None, false);
    let mut plan = policy::plan(
        Os::this(),
        home,
        &env,
        places.sealed.as_deref(),
        keyring,
        None,
        linux_uid,
    );
    if let Some(dir) = install.filter(|dir| *dir != home.join(".nexus")) {
        plan.closed.push(dir.to_path_buf());
        plan.read_only.extend(["bin", "lib"].map(|name| dir.join(name)));
    }
    plan.closed.extend(places.closed);
    plan.files.extend(places.files);
    plan
}

fn reopen_safe_folders(plan: &Plan) -> Plan {
    let (plan, dropped) = policy::without_escaping_open(plan, &|path| path.canonicalize().ok());
    if !dropped.is_empty() {
        static ESCAPING: OnceLock<()> = OnceLock::new();
        log_once(&ESCAPING, || {
            format!(
                "agent sandbox: these folders lead out of their closed folder through a link, so they stay closed: {dropped:?}"
            )
        });
    }
    plan
}

/// Logs `message` once per process for each `key`.
fn log_once(key: &'static OnceLock<()>, message: impl FnOnce() -> String) {
    if key.set(()).is_ok() {
        warn(&message());
    }
}

/// To the log, or to standard error in a host that has no logger.
fn warn(message: &str) {
    if log::log_enabled!(log::Level::Warn) {
        log::warn!("{message}");
    } else {
        eprintln!("nexus-host: {message}");
    }
}

/// Create `~/.nexus` and `~/.nexus/pages` when missing so the sandbox can mount them or set their access.
/// Refuse links and non-folders at `.nexus` and at its `pages`, `bin` and `lib` entries.
#[cfg(not(target_os = "linux"))]
fn ensure_folders(home: &Path, install: Option<&Path>) -> io::Result<()> {
    let nexus = home.join(".nexus");
    ensure_directory(&nexus, true)?;
    check_reopened(&nexus, true)?;
    if let Some(dir) = install.filter(|dir| *dir != nexus) {
        ensure_directory(dir, true)?;
        check_install_folders(dir)?;
    }
    Ok(())
}

/// A direct child of home gives the sandbox a stable entry to close.
/// Closing the install folder alone does not protect it from changes to an open parent.
fn protected_install(home: &Path) -> Option<PathBuf> {
    let configured = std::env::var_os("NEXUS_INSTALL_DIR").filter(|value| !value.is_empty());
    let dir = configured.map(PathBuf::from).unwrap_or_else(|| home.join(".nexus"));
    (dir.is_absolute() && dir.parent() == Some(home)).then_some(dir)
}

fn check_install_folders(dir: &Path) -> io::Result<()> {
    ensure_directory(dir, false)?;
    ensure_directory(&dir.join("bin"), false)?;
    ensure_directory(&dir.join("lib"), false)
}

/// The workbench's hook for agent launches, probes and shared terminals. Each failure of the sandbox itself is
/// [`Unavailable`], which gives the session's error its code. A probe that ran out of time stays a timeout.
fn wrap(spawn: &Spawn, agent: SessionAgent, thread: Option<&str>, purpose: Use<'_>) -> io::Result<Option<Spawn>> {
    wrap_in_sandbox(spawn, agent, thread, purpose).map_err(|error| {
        let coded = error.get_ref().is_some_and(|error| error.is::<Unavailable>());
        if coded || error.kind() == io::ErrorKind::TimedOut {
            error
        } else {
            io::Error::other(Unavailable(error.to_string()))
        }
    })
}

fn wrap_in_sandbox(
    spawn: &Spawn,
    agent: SessionAgent,
    thread: Option<&str>,
    purpose: Use<'_>,
) -> io::Result<Option<Spawn>> {
    let configure_agent = !matches!(&purpose, Use::Terminal);
    let (policy, deadline) = match &purpose {
        Use::Agent(policy, _) => (*policy, None),
        Use::Probe(policy, deadline, _) => (*policy, Some(*deadline)),
        Use::Terminal => (Policy::Desktop, None),
    };
    #[cfg(windows)]
    if !configure_agent {
        return Err(io::Error::other(
            "Shared terminals are unavailable in sandboxed Windows sessions. Use the agent's own command tools.",
        ));
    }
    if let Some(deadline) = deadline {
        nexus_workbench::agent_sandbox::probe_remaining(deadline)?;
    }
    let home = places().home;
    let Some((home, sandbox)) = launch_decision(policy, home.as_deref(), || tool(deadline))? else {
        return Ok(None);
    };
    clear_moved_secrets()?;
    #[cfg(target_os = "macos")]
    let mut configured;
    #[cfg(target_os = "macos")]
    let spawn = if configure_agent && agent == SessionAgent::Claude {
        configured = spawn.clone();
        let notice = match purpose {
            Use::Agent(_, notice) => Some(notice),
            _ => None,
        };
        let session = notice.is_some() && thread.is_some();
        let text = claude_settings::configure(&mut configured, home, session)?;
        if let Some(notice) = notice {
            *notice = text;
        }
        &configured
    } else {
        spawn
    };
    let wrapped = wrap_with(spawn, agent, thread, home, sandbox, configure_agent)?;
    #[cfg(target_os = "linux")]
    let wrapped = match purpose {
        Use::Probe(_, _, end) => bwrap_probe_lifetime(wrapped, Some(end)),
        _ => wrapped,
    };
    if let Some(deadline) = deadline {
        nexus_workbench::agent_sandbox::probe_remaining(deadline)?;
    }
    Ok(Some(wrapped))
}

/// The stores of this process, which [`clear_moved_secrets`] looks at.
static SECRETS: Mutex<Vec<Vault>> = Mutex::new(Vec::new());

/// Finishes the moves into `vault` before each agent that starts in the sandbox.
pub fn clear_before_agents(vault: Vault) {
    SECRETS.lock().unwrap_or_else(PoisonError::into_inner).push(vault);
}

/// An agent starts in the sandbox only once every saved value has moved.
pub(crate) fn clear_moved_secrets() -> io::Result<()> {
    let secrets = SECRETS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    secrets.iter().try_for_each(|vault| {
        vault.clear_moved().map_err(|error| {
            io::Error::other(Unavailable(match vault.is_broken() {
                true => format!("The agent did not start. {error}"),
                false => {
                    format!("The agent did not start, because Nexus could not finish moving a saved value. {error}")
                }
            }))
        })
    })
}

fn launch_decision<T>(
    policy: Policy,
    home: Option<&Path>,
    tool: impl FnOnce() -> io::Result<T>,
) -> io::Result<Option<(&Path, T)>> {
    if policy == Policy::Exempt {
        return Ok(None);
    }
    Ok(Some((sandbox_home(home)?, tool()?)))
}

fn sandbox_home(home: Option<&Path>) -> io::Result<&Path> {
    home.filter(|home| home.is_absolute())
        .ok_or_else(|| sandbox_start_error("Set your home folder to an absolute path."))
}

fn sandbox_start_error(reason: &str) -> io::Error {
    io::Error::other(Unavailable(format!(
        "The agent sandbox could not start. {reason} Unset NEXUS_DESKTOP_AGENT_SANDBOX to run agents without the sandbox."
    )))
}

#[cfg(any(target_os = "linux", windows))]
type SandboxTool = PathBuf;
#[cfg(target_os = "macos")]
type SandboxTool = &'static Path;
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
type SandboxTool = std::convert::Infallible;

fn wrap_with(
    spawn: &Spawn,
    agent: SessionAgent,
    thread: Option<&str>,
    home: &Path,
    sandbox: SandboxTool,
    #[cfg_attr(target_os = "macos", allow(unused_variables))] configure_agent: bool,
) -> io::Result<Spawn> {
    // A sandbox applies from here on. Its folders exist first, so bubblewrap covers and binds them.
    let install = protected_install(home);
    #[cfg(not(target_os = "linux"))]
    ensure_folders(home, install.as_deref())?;
    let mut plan = plan_with_install(home, install.as_deref());
    #[cfg(target_os = "linux")]
    linux::prepare(&plan)?;
    // Windows sets access only on folders that are there: a cloud machine key made later would stay open.
    #[cfg(windows)]
    for dir in plan.closed.iter().filter(|dir| dir.parent().is_some_and(Path::is_dir)) {
        ensure_directory(dir, true)?;
    }
    let session = if matches!(Os::this(), Os::Mac | Os::Linux) {
        use nexus_workbench::secret_files;

        let base = store_secrets(&policy::secrets_base(home));
        let session = match (agent.kind(), thread) {
            (SessionKind::Coding(_), Some(thread)) => secret_files::prepare_session_dir(&base, thread).map(Some),
            // The base must exist for the sandbox to cover it.
            _ => secret_files::prepare_base_dir(&base).map(|()| None),
        };
        session.map_err(|cause| {
            std::io::Error::other(format!(
                "Nexus could not prepare the agent sandbox's secrets folder: {cause}"
            ))
        })?
    } else {
        None
    };
    plan.open.extend(session.iter().cloned());
    let plan = reopen_safe_folders(&plan);
    if session.as_ref().is_some_and(|path| !plan.open.contains(path)) {
        return Err(std::io::Error::other(
            "The sandbox cannot open this session's secrets folder.",
        ));
    }
    let spawn = spawn.clone();
    #[cfg(windows)]
    {
        let mut spawn = spawn;
        if configure_agent && agent == SessionAgent::Claude && thread.is_some() {
            policy::with_claude_denies(&mut spawn.args, &plan, home, &[]);
        }
        windows_launcher(spawn, sandbox, plan, home, install)
    }
    #[cfg(target_os = "linux")]
    {
        let bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS");
        let keyring = places().keyring;
        if !configure_agent {
            sandboxed_terminal(spawn, &plan, sandbox, bus.as_deref(), keyring)
        } else {
            sandboxed_with(
                spawn,
                &plan,
                sandbox,
                bus.as_deref(),
                keyring,
                (agent == SessionAgent::Claude && thread.is_some()).then_some(home),
            )
        }
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    Ok(sandboxed_with(spawn, &plan, sandbox))
}

#[cfg(target_os = "linux")]
fn bwrap_probe_lifetime(mut wrapped: Spawn, end: Option<nexus_workbench::agent_sandbox::ProbeEnd>) -> Spawn {
    // Let renewal finish after Desktop exits. A hung probe can then outlive Desktop.
    if end == Some(nexus_workbench::agent_sandbox::ProbeEnd::RenewLogin)
        && let Some(flag) = wrapped.args.iter().position(|arg| arg == "--die-with-parent")
    {
        wrapped.args.remove(flag);
    }
    wrapped
}

#[cfg(target_os = "macos")]
fn with_resolved_paths(plan: &Plan) -> Plan {
    let (plan, _) = policy::without_escaping_open(plan, &|path| path.canonicalize().ok());
    Plan {
        closed: with_real_places(plan.closed.clone()),
        open: with_resolved_spellings(plan.open.clone()),
        read_only: with_resolved_spellings(plan.read_only.clone()),
        files: with_real_places(plan.files.clone()),
        runtime_dirs: with_resolved_spellings(plan.runtime_dirs.clone()),
    }
}

/// [`with_resolved_spellings`] for what is closed. A path that is not there yet is closed too, at the real path that it
/// gets later. An open folder is never resolved so: it opens only where it is now.
#[cfg(target_os = "macos")]
fn with_real_places(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let real: Vec<PathBuf> = paths
        .iter()
        .map(|path| real_place(path))
        .filter(|real| !paths.contains(real))
        .collect();
    paths.extend(real);
    paths
}

/// The real path of `path`, also when its last parts are not there yet.
#[cfg(any(target_os = "macos", all(test, unix)))]
fn real_place(path: &Path) -> PathBuf {
    let real = path.ancestors().find_map(|there| {
        let rest = path.strip_prefix(there).ok()?;
        Some((there.canonicalize().ok()?, rest))
    });
    match real {
        Some((there, rest)) if rest.as_os_str().is_empty() => there,
        Some((there, rest)) => there.join(rest),
        None => path.to_path_buf(),
    }
}

#[cfg(target_os = "macos")]
fn with_resolved_spellings(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    // Seatbelt matches the real path: list the resolved one too when a folder is reached through a link.
    let resolved: Vec<PathBuf> = paths
        .iter()
        .filter_map(|path| path.canonicalize().ok().filter(|real| real != path))
        .collect();
    paths.extend(resolved);
    paths
}

#[cfg(all(test, unix))]
fn sandboxed(spawn: Spawn, plan: &Plan) -> Spawn {
    let tool = tool(None).expect("sandbox available");
    #[cfg(target_os = "linux")]
    let wrapped = sandboxed_with(spawn, plan, tool, None, false, None).expect("checked Linux plan");
    #[cfg(not(target_os = "linux"))]
    let wrapped = sandboxed_with(spawn, plan, tool);
    wrapped
}

#[cfg(target_os = "macos")]
const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

#[cfg(target_os = "macos")]
fn tool(deadline: Option<std::time::Instant>) -> io::Result<SandboxTool> {
    let sandbox_exec = Path::new(SANDBOX_EXEC);
    if !sandbox_exec.is_file() {
        return Err(sandbox_start_error(
            "Sandbox-exec is unavailable. Restore it at /usr/bin/sandbox-exec.",
        ));
    }
    let mut command = nexus_workbench::process::command(sandbox_exec);
    command
        .arg("-p")
        .arg(policy::seatbelt_profile(&Plan::default(), &Default::default()))
        .arg("/usr/bin/true");
    if probe_sandbox(command, deadline) {
        Ok(sandbox_exec)
    } else {
        Err(sandbox_start_error(
            "Sandbox-exec could not start a sandbox here. Restore a working copy at /usr/bin/sandbox-exec.",
        ))
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn probe_sandbox(command: std::process::Command, deadline: Option<std::time::Instant>) -> bool {
    let cap = std::time::Instant::now() + std::time::Duration::from_secs(2);
    nexus_workbench::process::stdout_before(command, deadline.map_or(cap, |deadline| deadline.min(cap)))
        .is_some_and(|(status, _)| status.success())
}

#[cfg(target_os = "macos")]
fn sandboxed_with(spawn: Spawn, plan: &Plan, sandbox_exec: &'static Path) -> Spawn {
    let plan = with_resolved_paths(plan);
    let profile = policy::seatbelt_profile(&plan, &policy::held_places(&plan));
    let mut args = vec!["-p".to_string(), profile];
    args.push(spawn.program.to_string_lossy().into_owned());
    args.extend(spawn.args);
    Spawn {
        program: sandbox_exec.to_path_buf(),
        args,
        ..spawn
    }
}

#[cfg(target_os = "linux")]
fn tool(deadline: Option<std::time::Instant>) -> io::Result<SandboxTool> {
    const INSTALL: &str = "Install your system's bubblewrap package to provide a working /usr/bin/bwrap or equivalent.";
    let mut candidates = trusted_executables(BWRAP_PATHS.map(Path::new)).peekable();
    if candidates.peek().is_none() {
        return Err(sandbox_start_error(&format!(
            "No bubblewrap was found at a trusted system path. {INSTALL}"
        )));
    }
    for bwrap in candidates {
        let mut command = nexus_workbench::process::command(&bwrap);
        command
            .args(policy::bwrap_args(&Plan::default()))
            .args(["--", "/bin/sh", "-c", ":"]);
        if probe_sandbox(command, deadline) {
            return Ok(bwrap);
        }
    }
    Err(sandbox_start_error(&nexus_workbench::agent_sandbox::system_fix()))
}

/// Whether an agent's own sandbox can start on this computer: alone, or `inside` the Nexus one, as Codex and Claude
/// Code need it (with processes and a network of its own). It starts one, for the system's rules decide and no version
/// says them. None: not known, for example without a bubblewrap of the system.
pub fn own_sandbox_starts(inside: bool) -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        let own = trusted_executables(BWRAP_PATHS.map(Path::new)).next()?;
        let own_args = [
            "--dev-bind",
            "/",
            "/",
            "--unshare-pid",
            "--unshare-net",
            "--proc",
            "/proc",
            "--",
        ];
        let mut command = if inside {
            let mut command = nexus_workbench::process::command(tool(None).ok()?);
            command.args(policy::bwrap_args(&Plan::default())).arg("--").arg(own);
            command
        } else {
            nexus_workbench::process::command(own)
        };
        command.args(own_args).args(["/bin/sh", "-c", ":"]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        nexus_workbench::process::stdout_before(command, deadline).map(|(status, _)| status.success())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = inside;
        None
    }
}

#[cfg(target_os = "linux")]
const BWRAP_PATHS: [&str; 5] = [
    "/usr/bin/bwrap",
    "/bin/bwrap",
    "/usr/local/bin/bwrap",
    "/run/current-system/sw/bin/bwrap",
    "/run/current-system/profile/bin/bwrap",
];

#[cfg(target_os = "linux")]
fn trusted_executables<'a>(candidates: impl IntoIterator<Item = &'a Path>) -> impl Iterator<Item = PathBuf> {
    use std::os::unix::fs::MetadataExt;

    candidates
        .into_iter()
        .filter_map(|path| resolve_executable(path, &|_, metadata| metadata.uid()))
}

#[cfg(target_os = "linux")]
fn resolve_executable(path: &Path, owner: &dyn Fn(&Path, &std::fs::Metadata) -> u32) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;

    let resolved = path.canonicalize().ok()?;
    let file = resolved.metadata().ok()?;
    if !file.is_file() || file.mode() & 0o111 == 0 || !protected_owner_mode(owner(&resolved, &file), file.mode(), false)
    {
        return None;
    }
    for spelling in [path, &resolved] {
        for (depth, entry) in spelling.ancestors().enumerate() {
            let link = entry.symlink_metadata().ok()?;
            if owner(entry, &link) != 0 {
                return None;
            }
            if depth > 0 {
                let dir = entry.metadata().ok()?;
                if !dir.is_dir() || !protected_owner_mode(owner(entry, &dir), dir.mode(), depth > 1) {
                    return None;
                }
            }
        }
    }
    Some(resolved)
}

#[cfg(target_os = "linux")]
fn protected_owner_mode(owner: u32, mode: u32, ancestor: bool) -> bool {
    // A sticky store directory protects its root-owned entries even when other users can create entries there.
    owner == 0 && (mode & 0o022 == 0 || ancestor && mode & 0o1000 != 0)
}

#[cfg(target_os = "linux")]
fn sandboxed_with(
    mut spawn: Spawn,
    requested: &Plan,
    bwrap: PathBuf,
    bus: Option<&std::ffi::OsStr>,
    keyring: bool,
    claude_home: Option<&Path>,
) -> io::Result<Spawn> {
    let mut plan = linux::checked_mounts(requested)?;
    let mut bus_aliases = Vec::new();
    if let Some(address) = bus {
        linux::add_session_bus_paths(&mut plan, &mut bus_aliases, address, keyring)?;
    }
    if let Some(home) = claude_home {
        let mut rules = plan.clone();
        rules.closed.extend(requested.closed.iter().cloned());
        rules.open.extend(requested.open.iter().cloned());
        rules.read_only.extend(requested.read_only.iter().cloned());
        rules.runtime_dirs.extend(requested.runtime_dirs.iter().cloned());
        rules.files.extend(requested.files.iter().cloned());
        rules.files.extend(bus_aliases);
        let secrets = policy::secrets_base(home);
        let shell_only: Vec<_> = secrets.canonicalize().into_iter().collect();
        policy::with_claude_denies(&mut spawn.args, &rules, home, &shell_only);
    }
    let mut args = policy::bwrap_args(&plan);
    for name in [
        "DBUS_SESSION_BUS_ADDRESS",
        "DBUS_STARTER_ADDRESS",
        "DBUS_STARTER_BUS_TYPE",
    ] {
        spawn.env.remove(name);
    }
    args.push("--".into());
    args.push(spawn.program.to_string_lossy().into_owned());
    args.extend(spawn.args);
    Ok(Spawn {
        program: bwrap,
        args,
        ..spawn
    })
}

#[cfg(target_os = "linux")]
fn terminal_env() -> Option<&'static Path> {
    use std::os::unix::fs::MetadataExt;
    const PATHS: [&str; 4] = [
        "/usr/bin/env",
        "/bin/env",
        "/run/current-system/sw/bin/env",
        "/run/current-system/profile/bin/env",
    ];
    static ENV: OnceLock<Option<&'static Path>> = OnceLock::new();
    *ENV.get_or_init(|| {
        PATHS.into_iter().map(Path::new).find(|path| {
            resolve_executable(path, &|_, metadata| metadata.uid()).is_some()
                && probe_sandbox(
                    {
                        let mut command = nexus_workbench::process::command(path);
                        command.args([
                            "--ignore-signal=INT,QUIT,TSTP",
                            "--default-signal=INT,QUIT,TSTP",
                            "--",
                            "/bin/true",
                        ]);
                        command
                    },
                    None,
                )
        })
    })
}

/// Keep terminal signals from ending the Bubblewrap monitor before the foreground command can handle them.
#[cfg(target_os = "linux")]
fn sandboxed_terminal(
    mut spawn: Spawn,
    plan: &Plan,
    bwrap: PathBuf,
    bus: Option<&std::ffi::OsStr>,
    keyring: bool,
) -> io::Result<Spawn> {
    let env = terminal_env().ok_or_else(|| {
        io::Error::other("Nexus could not start the sandboxed terminal. Install GNU coreutils and restart Nexus.")
    })?;
    let mut args = vec![
        "--default-signal=INT,QUIT,TSTP".into(),
        "--".into(),
        spawn.program.to_string_lossy().into_owned(),
    ];
    args.extend(spawn.args);
    spawn.args = args;
    spawn.program = env.into();
    let wrapped = sandboxed_with(spawn, plan, bwrap, bus, keyring, None)?;
    let mut args = vec![
        "--ignore-signal=INT,QUIT,TSTP".into(),
        "--".into(),
        wrapped.program.to_string_lossy().into_owned(),
    ];
    args.extend(wrapped.args);
    Ok(Spawn {
        program: env.into(),
        args,
        ..wrapped
    })
}

#[cfg(windows)]
fn tool(_deadline: Option<std::time::Instant>) -> io::Result<SandboxTool> {
    SERVES
        .get()
        .and_then(|()| std::env::current_exe().ok())
        .filter(|launcher| launcher.is_file())
        .ok_or_else(|| sandbox_start_error("The Windows launcher is unavailable. Reinstall Nexus."))
}

/// The parent selects the folders and permissions before replacing the agent's environment.
#[cfg(windows)]
#[derive(serde::Deserialize, serde::Serialize)]
struct WindowsLauncherContext {
    home: PathBuf,
    install: Option<PathBuf>,
    data: PathBuf,
    icacls: PathBuf,
    plan: Plan,
}

#[cfg(windows)]
fn windows_launcher(
    mut spawn: Spawn,
    launcher: PathBuf,
    plan: Plan,
    home: &Path,
    install: Option<PathBuf>,
) -> io::Result<Spawn> {
    let data = places()
        .data
        .filter(|data| data.is_absolute())
        .ok_or_else(|| sandbox_start_error("Restore the absolute path to the Nexus data folder."))?;
    let context = serde_json::to_string(&WindowsLauncherContext {
        home: home.to_path_buf(),
        install,
        data,
        icacls: windows_access::icacls()?,
        plan,
    })?;
    spawn.env.retain(|key, _| !key.eq_ignore_ascii_case(policy::FLAG));
    spawn.env.insert(policy::FLAG.into(), "1".into());
    let mut args = vec![OUTER.to_owned(), context, spawn.program.to_string_lossy().into_owned()];
    args.extend(spawn.args);
    Ok(Spawn {
        program: launcher,
        args,
        ..spawn
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn tool(_deadline: Option<std::time::Instant>) -> io::Result<SandboxTool> {
    Err(sandbox_start_error("The sandbox is unavailable on this system."))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn sandboxed_with(_spawn: Spawn, _plan: &Plan, never: std::convert::Infallible) -> Spawn {
    match never {}
}

/// Set once [`launcher`] ran in this process: Windows agents can start through its binary.
#[cfg(windows)]
static SERVES: OnceLock<()> = OnceLock::new();

/// Keeps agents from reading this process's memory: on Linux no same-user attach (`PR_SET_DUMPABLE` 0), on Windows a
/// deny entry for restricted processes on this process. macOS already refuses another program this process's task.
fn harden() {
    #[cfg(target_os = "linux")]
    if let Err(error) = nexus_process_tree::not_dumpable() {
        warn(&format!("agent sandbox: this process stays open to attach: {error}"));
    }
    #[cfg(windows)]
    if let Err(error) = nexus_process_tree::restricted::close_this_process() {
        warn(&format!(
            "agent sandbox: this process stays open to restricted processes: {error}"
        ));
    }
}

/// First in `main`: the exit code when this process is the Windows launcher of an agent. A binary that does not call it
/// starts no agent in the sandbox on Windows.
pub fn launcher() -> Option<i32> {
    #[cfg(windows)]
    if policy::enabled() {
        let mut args = std::env::args().skip(1);
        match args.next().as_deref() {
            Some(OUTER) => return Some(outer(args.collect())),
            Some(INNER) => return Some(inner(args.collect())),
            _ => {
                let _ = SERVES.set(());
            }
        }
    }
    None
}

/// Whether this process already said where things are, as Nexus for desktop's binary does before it runs its service.
pub(crate) fn served() -> bool {
    PLACES.get().is_some()
}

/// With the sandbox on, installs the launch hook in this process, and keeps its memory from agents. `find` says where
/// things are at each launch.
pub fn serve(find: impl Fn() -> Places + Send + Sync + 'static) {
    let _ = PLACES.set(Box::new(find));
    #[cfg(windows)]
    nexus_workbench::agent_sandbox::install_windows_probe_jobs();
    if !policy::enabled() {
        return;
    }
    let install = places().home.as_deref().and_then(protected_install);
    nexus_workbench::nexus_runtime::restrict_to_install_dir(install.filter(|dir| check_install_folders(dir).is_ok()));
    nexus_workbench::agent_sandbox::install(wrap, classify);
    harden();
}

/// The launcher in the assigned job closes the folders and runs [`INNER`] on a restricted token.
#[cfg(windows)]
fn outer(command: Vec<String>) -> i32 {
    if !nexus_process_tree::restricted::in_job() {
        eprintln!(
            "{}",
            sandbox_start_error("The Windows launcher could not isolate the agent process. Try again.")
        );
        return 1;
    }
    let [context, command @ ..] = command.as_slice() else {
        return 2;
    };
    let Ok(context) = serde_json::from_str::<WindowsLauncherContext>(context) else {
        eprintln!("Nexus could not read the folders for this sandbox. Try starting the agent again.");
        return 2;
    };
    let WindowsLauncherContext {
        home,
        install,
        data,
        icacls,
        plan,
    } = context;
    if !home.is_absolute()
        || !data.is_absolute()
        || !icacls.is_absolute()
        || install.as_deref().is_some_and(|dir| dir.parent() != Some(&home))
    {
        eprintln!("Nexus could not locate the sandbox folders. Restart Nexus and try again.");
        return 2;
    }
    let prepared =
        ensure_folders(&home, install.as_deref()).and_then(|()| windows_access::close_folders_with(&plan, &icacls));
    if let Err(error) = prepared {
        eprintln!("{error}");
        return 1;
    }
    let Ok(this) = std::env::current_exe() else {
        eprintln!("nexus agent sandbox: this program's path is unknown");
        return 1;
    };
    let mut line = vec![this.to_string_lossy().into_owned(), INNER.to_string()];
    line.extend_from_slice(command);
    match nexus_process_tree::restricted::run_restricted(policy::windows_command_line(&line).as_ref()) {
        Ok(code) => i32::from_ne_bytes(code.to_ne_bytes()),
        Err(error) => {
            eprintln!("nexus agent sandbox: could not start the agent on a restricted token: {error}");
            1
        }
    }
}

/// The restricted launcher: starts the agent with this process's handles, environment and folder.
#[cfg(windows)]
fn inner(command: Vec<String>) -> i32 {
    let Some((program, args)) = command.split_first() else {
        eprintln!("nexus agent sandbox: no program to start");
        return 2;
    };
    match nexus_workbench::process::command(program).args(args).status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(error) => {
            eprintln!("nexus agent sandbox: could not start {program}: {error}");
            1
        }
    }
}

#[cfg(test)]
#[path = "agent_sandbox_tests.rs"]
mod tests;

#[cfg(all(test, unix, not(target_os = "linux")))]
mod folder_tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn the_sandbox_refuses_links_on_reopened_nexus_folders() {
        let home = tempfile::tempdir().expect("home");
        let nexus = home.path().join(".nexus");
        std::fs::create_dir(&nexus).expect("create .nexus");
        for name in ["pages", "bin", "lib"] {
            let link = nexus.join(name);
            symlink("local-acp", &link).expect("set an invalid sandbox folder");
            assert!(ensure_folders(home.path(), None).is_err());
            std::fs::remove_file(link).expect("remove fixture link");
        }
    }

    #[test]
    fn the_sandbox_explains_how_to_replace_a_linked_nexus_directory() {
        let home = tempfile::tempdir().expect("home");
        let nexus = home.path().join(".nexus");
        symlink("elsewhere", &nexus).expect("link .nexus");
        let error = ensure_folders(home.path(), None).expect_err("refuse a linked .nexus");
        let error = error.to_string();
        assert!(error.contains("Replace the link") && error.contains(&nexus.display().to_string()));
    }

    #[test]
    fn the_sandbox_requires_the_closed_nexus_directory() {
        let root = tempfile::tempdir().expect("home parent");
        let home = root.path().join("home");
        std::fs::write(&home, "a file in place of the home directory").expect("unusable home");
        assert!(ensure_folders(&home, None).is_err());
        assert!(!home.join(".nexus").exists());
    }
}
