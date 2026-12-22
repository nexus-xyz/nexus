//! Runs local coding agents and custom ACP agents in the sandbox from `nexus_desktop_core::agent_sandbox`.
//! The policy (what is closed, the Seatbelt profile, bubblewrap's arguments) lives there; this module applies it on
//! each system:
//!
//! - [`serve`], first in `main` after the web helpers, installs the workbench's hook ([`wrap`]) in every process of
//!   this binary (the app and its background service), keeps this process's memory from agents ([`harden`]), and
//!   runs the Windows launcher when this process is one.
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
//! - Windows: under this binary as a launcher ([`OUTER`]): it closes the folders to restricted processes, waits until
//!   the workbench put it in the run's Job Object, and starts itself again on a restricted token ([`INNER`]), which
//!   starts the agent. So the agent and everything it starts are in the job, and on the restricted token.
//!
//! Closing the bus stops bus notifications and keyring-backed credential helpers such as `git-credential-libsecret`
//! and `docker-credential-secretservice`. Use `GH_TOKEN` for `gh` or a file credential store for your tool.
//! Rootless Docker and Podman, display input, and localhost SSH sit outside this protection.
//!
//! Agent checks, sign-in, sign-out and updates use the same sandbox policy as sessions.
//! On Linux and macOS, agent checks leave every session's secrets folder closed.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use nexus_desktop_core::agent_sandbox::{self as policy, Os, Plan};
use nexus_desktop_mcp::secret_request::FOLDER;
use nexus_workbench::agent_sandbox::{Policy, Use};
use nexus_workbench::event::{SessionAgent, SessionKind};
use nexus_workbench::process::Spawn;

use crate::paths::home;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(all(test, target_os = "linux"))]
mod local_acp_tests;
#[cfg(all(test, target_os = "macos"))]
mod seatbelt_tests;
#[cfg(all(test, unix))]
mod terminal_tests;
#[cfg(windows)]
mod windows_access;
#[cfg(windows)]
pub use windows_access::close_folders;

/// The Windows launcher's first argument: close the folders and start [`INNER`] on a restricted token.
pub const OUTER: &str = "--nexus-agent-sandbox";
/// The restricted launcher's first argument: start the agent, wait for it, exit with its code.
pub const INNER: &str = "--nexus-agent-sandbox-run";
#[cfg(windows)]
const OUTER_PROBE: &str = "--nexus-agent-sandbox-probe";

/// The folder of the Windows sealed vault (`nexus_desktop_core::sealed_vault`).
pub fn sealed_dir() -> Option<PathBuf> {
    crate::paths::person_dir("local-data", dirs::data_local_dir)
        .map(|dir| dir.join("nexus-desktop-gpui").join("sealed"))
}

/// Where the app keeps requested secrets (`nexus_desktop_core::agent_sandbox::secrets_base`), one folder per session.
/// Use the app's cache folder when there is no home folder.
pub fn secrets_dir() -> PathBuf {
    home()
        .map(|home| policy::secrets_base(&home))
        .unwrap_or_else(|| crate::paths::cache_dir().join(FOLDER))
}

// The background service can receive a different store through --data.
static SERVICE_DATA: OnceLock<PathBuf> = OnceLock::new();

pub fn service_secrets(data: &Path) -> PathBuf {
    let data = SERVICE_DATA.get_or_init(|| data.to_owned());
    remove_old_secret_files(data);
    owned_secrets_dir()
}

fn store_secrets(root: &Path) -> PathBuf {
    let data = SERVICE_DATA.get().cloned().or_else(crate::paths::data_dir);
    match data {
        Some(data) => nexus_workbench::secret_files::store_base(root, &data),
        None => root.to_owned(),
    }
}

pub fn owned_secrets_dir() -> PathBuf {
    store_secrets(&secrets_dir())
}

/// Deletes the requested secrets that earlier builds kept in the app's cache folder.
pub fn remove_old_secret_files(data: &Path) {
    // Only the default store owns the unscoped cache from earlier builds.
    if crate::paths::data_dir().as_deref() != Some(data) {
        return;
    }
    let app_cache = crate::paths::cache_dir();
    let old = app_cache.join(FOLDER);
    if old == secrets_dir() {
        return;
    }
    remove_unless_linked(app_cache.parent().unwrap_or(&app_cache), &old);
}

/// Removes `dir` with everything in it, unless `root`, `dir` or a folder between them is a link: an agent could have
/// put one there to have another folder deleted. `remove_dir_all` itself does not follow a link inside `dir`.
fn remove_unless_linked(root: &Path, dir: &Path) {
    let linked = dir
        .ancestors()
        .take_while(|folder| folder.starts_with(root))
        .find(|folder| std::fs::symlink_metadata(folder).is_ok_and(|meta| meta.file_type().is_symlink()));
    if let Some(link) = linked {
        log::warn!(
            "agent sandbox: {} is a link, so the old requested-secrets folder {} stays",
            link.display(),
            dir.display()
        );
        return;
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// This computer's plan before reopening the launching session's folders.
fn plan_with_install(home: &Path, install: Option<&Path>) -> Plan {
    #[cfg(target_os = "linux")]
    let config = linux::settings_dir();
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
        nexus_desktop_core::secrets::linux_keyring_on()
            || crate::keychain::uses_linux_keyring(&crate::keychain::vault()),
    );
    #[cfg(not(target_os = "linux"))]
    let (linux_uid, keyring) = (None, false);
    let mut plan = policy::plan(
        Os::this(),
        home,
        &env,
        sealed_dir().as_deref(),
        keyring,
        None,
        linux_uid,
    );
    if let Some(dir) = install.filter(|dir| *dir != home.join(".nexus")) {
        plan.closed.push(dir.to_path_buf());
        plan.read_only.extend(["bin", "lib"].map(|name| dir.join(name)));
    }
    #[cfg(target_os = "linux")]
    let data = SERVICE_DATA.get().cloned().or_else(crate::paths::data_dir);
    #[cfg(not(target_os = "linux"))]
    let data = crate::paths::data_dir();
    if cfg!(unix)
        && let Some(data) = data
    {
        use nexus_desktop_core::{service, settings::APP_IDENTIFIER};
        plan.files
            .extend(["token", "outside-access.json"].map(|name| data.join(name)));
        // The allowed sessions socket shares these directories with the service socket.
        let fallback = service::socket(APP_IDENTIFIER, &data, None);
        let current = service::socket_here(APP_IDENTIFIER, &data);
        if current != fallback {
            plan.files.push(current);
        }
        plan.files.push(fallback);
    }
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
        log::warn!("{}", message());
    }
}

/// Create `~/.nexus` and `~/.nexus/pages` when missing so the sandbox can mount them or set their access.
/// Refuse links and non-folders at `.nexus` and at its `pages`, `bin` and `lib` entries.
#[cfg(not(target_os = "linux"))]
fn ensure_folders(home: &Path, install: Option<&Path>) -> io::Result<()> {
    let nexus = home.join(".nexus");
    ensure_directory(&nexus, true)?;
    check_reopened_nexus_folders(&nexus, true)?;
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

#[cfg(not(target_os = "linux"))]
pub(crate) fn check_reopened_nexus_folders(nexus: &Path, create_pages: bool) -> io::Result<()> {
    for (name, create) in [("pages", create_pages), ("bin", false), ("lib", false)] {
        ensure_directory(&nexus.join(name), create)?;
    }
    Ok(())
}

fn ensure_directory(path: &Path, create: bool) -> io::Result<()> {
    let metadata = std::fs::symlink_metadata(path).or_else(|error| {
        if error.kind() != io::ErrorKind::NotFound || !create {
            return Err(error);
        }
        nexus_client::config::create_private_dir(path)?;
        std::fs::symlink_metadata(path)
    });
    match metadata {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound && !create => Ok(()),
        result => Err(io::Error::other(match result {
            Ok(metadata) if metadata.is_symlink() => {
                format!("Replace the link at {} with a folder for the sandbox.", path.display())
            }
            Ok(_) => format!("The sandbox needs a directory at {}.", path.display()),
            Err(error) => format!("The sandbox cannot prepare {}. {error}", path.display()),
        })),
    }
}

fn classify(agent: SessionAgent, spawn: Option<&Spawn>) -> Policy {
    sandbox_policy(policy::enabled(), Os::this(), agent, || {
        spawn
            .zip(home().as_deref())
            .is_some_and(|(spawn, home)| policy::claude_sandbox_on(&claude_settings(spawn, home)))
    })
}

fn sandbox_policy(enabled: bool, os: Os, agent: SessionAgent, claude_owns_sandbox: impl FnOnce() -> bool) -> Policy {
    if !enabled || agent.kind() == SessionKind::Nexus || policy::left_out(os, agent) {
        Policy::Exempt
    } else if os == Os::Mac && agent == SessionAgent::Claude && claude_owns_sandbox() {
        Policy::Claude
    } else {
        Policy::Desktop
    }
}

/// The workbench's hook for agent launches, probes and shared terminals.
fn wrap(spawn: &Spawn, agent: SessionAgent, thread: Option<&str>, purpose: Use) -> io::Result<Option<Spawn>> {
    let (policy, configure_agent, deadline) = match purpose {
        Use::Agent(policy) => (policy, true, None),
        Use::Probe(policy, deadline, _) => (policy, true, Some(deadline)),
        Use::Terminal => (Policy::Desktop, false, None),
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
    let home = home();
    let Some((home, sandbox)) = launch_decision(policy, home.as_deref(), || tool(deadline))? else {
        return Ok(None);
    };
    let wrapped = wrap_with(spawn, agent, thread, home, sandbox, configure_agent)?;
    #[cfg(target_os = "linux")]
    let wrapped = match purpose {
        Use::Probe(_, _, end) => bwrap_probe_lifetime(wrapped, Some(end)),
        _ => wrapped,
    };
    Ok(Some(wrapped))
}

#[derive(Debug)]
enum Sandbox<T> {
    Desktop(T),
    Claude,
}

fn launch_decision<T>(
    policy: Policy,
    home: Option<&Path>,
    tool: impl FnOnce() -> io::Result<T>,
) -> io::Result<Option<(&Path, Sandbox<T>)>> {
    if policy == Policy::Exempt {
        return Ok(None);
    }
    let home = sandbox_home(home)?;
    let sandbox = if policy == Policy::Claude {
        Sandbox::Claude
    } else {
        Sandbox::Desktop(tool()?)
    };
    Ok(Some((home, sandbox)))
}

fn sandbox_home(home: Option<&Path>) -> io::Result<&Path> {
    home.filter(|home| home.is_absolute())
        .ok_or_else(|| sandbox_start_error("Set your home folder to an absolute path."))
}

fn sandbox_start_error(reason: &str) -> io::Error {
    io::Error::other(format!(
        "The agent sandbox could not start. {reason} Unset NEXUS_DESKTOP_AGENT_SANDBOX to run agents without the sandbox."
    ))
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
    sandbox: Sandbox<SandboxTool>,
    configure_agent: bool,
) -> io::Result<Spawn> {
    // A sandbox applies from here on. Its folders exist first, so bubblewrap covers and binds them.
    let install = protected_install(home);
    #[cfg(not(target_os = "linux"))]
    ensure_folders(home, install.as_deref())?;
    let mut plan = plan_with_install(home, install.as_deref());
    #[cfg(target_os = "linux")]
    linux::prepare(&plan)?;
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
    #[cfg(not(target_os = "linux"))]
    let mut spawn = spawn.clone();
    #[cfg(target_os = "linux")]
    let spawn = spawn.clone();
    #[cfg(not(target_os = "linux"))]
    let own_sandbox = matches!(sandbox, Sandbox::Claude);
    #[cfg(not(target_os = "linux"))]
    if configure_agent && agent == SessionAgent::Claude && (thread.is_some() || own_sandbox) {
        #[cfg(target_os = "macos")]
        let (plan, shell_only) = if own_sandbox {
            (
                with_resolved_paths(&plan),
                with_resolved_spellings(vec![policy::secrets_base(home)]),
            )
        } else {
            (plan.clone(), Vec::new())
        };
        #[cfg(not(target_os = "macos"))]
        let shell_only: Vec<PathBuf> = Vec::new();
        policy::with_claude_denies(&mut spawn.args, &plan, home, own_sandbox, &shell_only);
    }
    #[cfg(target_os = "linux")]
    let bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS");
    #[cfg(target_os = "linux")]
    let keyring = crate::keychain::uses_linux_keyring(&crate::keychain::vault());
    match sandbox {
        #[cfg(windows)]
        Sandbox::Desktop(tool) => windows_launcher(spawn, tool, plan, home, install, thread.is_none()),
        #[cfg(target_os = "linux")]
        Sandbox::Desktop(tool) if !configure_agent => sandboxed_terminal(spawn, &plan, tool, bus.as_deref(), keyring),
        #[cfg(target_os = "linux")]
        Sandbox::Desktop(tool) => sandboxed_with(
            spawn,
            &plan,
            tool,
            bus.as_deref(),
            keyring,
            (agent == SessionAgent::Claude && thread.is_some()).then_some(home),
        ),
        #[cfg(not(any(target_os = "linux", windows)))]
        Sandbox::Desktop(tool) => Ok(sandboxed_with(spawn, &plan, tool)),
        Sandbox::Claude => {
            static OWN: OnceLock<()> = OnceLock::new();
            log_once(&OWN, || {
                "agent sandbox: Claude Code keeps its own sandbox here, with the closed folders denied".to_string()
            });
            Ok(spawn)
        }
    }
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

/// Claude Code's settings layers for `spawn`, from lowest to highest precedence: user (`CLAUDE_CONFIG_DIR` or
/// `~/.claude`), the project's shared and local files, the launch's inline `--settings`, and managed settings.
fn claude_settings(spawn: &Spawn, home: &Path) -> Vec<Option<serde_json::Value>> {
    let read = |path: PathBuf| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    };
    let user = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".claude"));
    let inline = spawn
        .args
        .iter()
        .position(|arg| arg == "--settings")
        .and_then(|at| spawn.args.get(at + 1))
        .and_then(|value| serde_json::from_str::<serde_json::Value>(value).ok());
    let project = spawn.cwd.join(".claude");
    vec![
        read(user.join("settings.json")),
        read(project.join("settings.json")),
        read(project.join("settings.local.json")),
        inline,
        read(PathBuf::from(
            "/Library/Application Support/ClaudeCode/managed-settings.json",
        )),
    ]
}

#[cfg(target_os = "macos")]
fn with_resolved_paths(plan: &Plan) -> Plan {
    let (plan, _) = policy::without_escaping_open(plan, &|path| path.canonicalize().ok());
    Plan {
        closed: with_resolved_spellings(plan.closed.clone()),
        open: with_resolved_spellings(plan.open.clone()),
        read_only: with_resolved_spellings(plan.read_only.clone()),
        files: with_resolved_spellings(plan.files.clone()),
        runtime_dirs: with_resolved_spellings(plan.runtime_dirs.clone()),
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
        .arg(policy::seatbelt_profile(&Plan::default()))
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
    let mut args = vec!["-p".to_string(), policy::seatbelt_profile(&with_resolved_paths(plan))];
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
    Err(sandbox_start_error(&format!(
        "Bubblewrap could not start a sandbox with its own process namespace here. {INSTALL}"
    )))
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
        policy::with_claude_denies(&mut spawn.args, &rules, home, false, &shell_only);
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
    probe: bool,
) -> io::Result<Spawn> {
    let data = SERVICE_DATA
        .get()
        .cloned()
        .or_else(crate::paths::data_dir)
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
    let mode = if probe { OUTER_PROBE } else { OUTER };
    let mut args = vec![mode.to_owned(), context, spawn.program.to_string_lossy().into_owned()];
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

/// Set once [`serve`] ran in this process: it is a launcher Windows agents can start through.
#[cfg(windows)]
static SERVES: OnceLock<()> = OnceLock::new();

/// Keeps agents from reading this process's memory: on Linux no same-user attach (`PR_SET_DUMPABLE` 0), on Windows a
/// deny entry for restricted processes on this process. macOS already refuses another program this process's task.
fn harden() {
    #[cfg(target_os = "linux")]
    if let Err(error) = nexus_process_tree::not_dumpable() {
        log::warn!("agent sandbox: this process stays open to attach: {error}");
    }
    #[cfg(windows)]
    if let Err(error) = nexus_process_tree::restricted::close_this_process() {
        log::warn!("agent sandbox: this process stays open to restricted processes: {error}");
    }
}

/// Install local launch setup. With sandboxing on, install the shared wrapper and harden this process.
/// Return the Windows sandbox launcher's exit code when invoked as a launcher.
pub fn serve() -> Option<i32> {
    #[cfg(target_os = "macos")]
    crate::local_acp::install_registry_acl_check();
    #[cfg(target_os = "linux")]
    if crate::config::local_acp_enabled() {
        nexus_workbench::local_acp::install_launch_setup(
            crate::local_acp::check_launch_policy,
            crate::local_acp::prepare_cli_config,
        );
    }
    if !policy::enabled() {
        return None;
    }
    #[cfg(windows)]
    {
        let mut args = std::env::args().skip(1);
        match args.next().as_deref() {
            Some(OUTER) => return Some(outer(args.collect(), false)),
            Some(OUTER_PROBE) => return Some(outer(args.collect(), true)),
            Some(INNER) => return Some(inner(args.collect())),
            _ => {
                let _ = SERVES.set(());
            }
        }
    }
    let install = home().as_deref().and_then(protected_install);
    nexus_workbench::nexus_runtime::restrict_to_install_dir(install.filter(|dir| check_install_folders(dir).is_ok()));
    nexus_workbench::agent_sandbox::install(wrap, classify);
    harden();
    None
}

/// The unrestricted launcher: closes the folders, waits to be in the run's job (so what it starts joins it), and
/// runs [`INNER`] on the restricted token.
#[cfg(windows)]
fn outer(command: Vec<String>, probe: bool) -> i32 {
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
    if !probe {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !nexus_process_tree::restricted::in_job() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if !nexus_process_tree::restricted::in_job() {
            eprintln!(
                "{}",
                sandbox_start_error("The Windows launcher could not isolate the agent process. Try again.")
            );
            return 1;
        }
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
