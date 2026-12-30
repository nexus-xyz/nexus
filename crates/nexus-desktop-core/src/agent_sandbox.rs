//! Keep the desktop sign-in out of local coding agents and custom ACP agents. With [`FLAG`] on, an agent and its
//! subprocesses run in a sandbox that protects the Nexus sign-in and CLI.
//!
//! - `~/.nexus`, where `nexus auth login` saves its key and a Nexus host keeps its machine key. `~/.nexus/pages`
//!   stays writable for page edits. `~/.nexus/bin` and `~/.nexus/lib` stay readable so agents can run the CLI.
//! - A separate CLI installation directly in the home folder gets the same protection for `bin` and `lib`.
//! - Linux: Desktop prepares and closes its config folder, where `vault.json` keeps the sign-in.
//!   The sandbox covers the bus socket and systemd folder in `$XDG_RUNTIME_DIR` and `/run/user/<uid>` at launch.
//!   It also covers known session bus sockets and `~/.dbus` if present.
//!   It covers existing runtime keyring folders when Desktop uses the Secret Service or `NEXUS_DESKTOP_LINUX_KEYRING` is on.
//!   Desktop refuses to launch with an uncovered session bus address when it is set to use the Secret Service.
//!   Closing the bus stops bus notifications and keyring credential helpers.
//!   Use `GH_TOKEN` for `gh` or a file credential store for your tool.
//! - Windows: the folder of the sealed vault, where the app keeps the sign-in in place of Credential Manager while the
//!   switch is on. Any process of the person's can read Credential Manager, a restricted one too.
//!
//! On macOS and Windows the app's data folder is also its config folder. Its worktrees, plan accounts, and model
//! catalogs stay open. This folder holds no sign-in. On every system the sandbox closes its `cloud` folder, which
//! holds the SSH key of each cloud machine (`nexus_host::agent_sandbox::desktop_closed_folders`). It also closes the
//! session store in the data folder, with its schedules and their approvals (`nexus_host::agent_sandbox::store_files`).
//! Agents reach the store only through the app's tools.
//! On macOS the sign-in stays in the Keychain, where its item's access list makes macOS ask the person before another program reads it; closing
//! the Keychain would also close Claude Code's own login there.
//!
//! How each system enforces it:
//!
//! - macOS: `sandbox-exec` with a Seatbelt profile ([`seatbelt_profile`]): everything allowed, then the closed folders
//!   denied, then the readable and writable folders allowed again with their respective access.
//! - Linux: bubblewrap ([`bwrap_args`]) binds the filesystem, then masks closed folders with tmpfs and files with
//!   `/dev/null`. It binds the open and read-only folders back. Bubblewrap isolates SysV IPC and POSIX message queues.
//!   It leaves `/dev/shm` and memfd shared for Chromium, PipeWire, and Wayland. X11 MIT-SHM can
//!   fall back to the X11 socket. Rootless Docker and Podman, display input, and localhost SSH sit outside this protection.
//!   The agent gets its own process namespace and `/proc`. Desktop stops the launch if bubblewrap cannot create them.
//!   Landlock allows access under selected folders. To close `~/.nexus`, Desktop would need to list every other
//!   entry in the home folder. New entries would remain closed until the next launch.
//! - Windows: a restricted token (`nexus_process_tree::restricted`) and access rules for `NT AUTHORITY\RESTRICTED`
//!   ([`icacls_args`]). The person's own processes never carry that SID. A single closed file gets the entry itself,
//!   and its folder an entry that keeps restricted processes from replacing it. Nexus's own rewrites of the file keep
//!   the entry ([`crate::atomic_file::write_atomic_closed`]).
//!
//! Linux and macOS close the requested-secrets folder ([`secrets_base`], `~/.nexus-secrets`).
//! Only the launching session's folder stays open.
//! On Linux, a mount point covers this folder directly under the home folder.
//! On Windows, requested-secret folders stay open because all sandboxed agents share the RESTRICTED SID.
//!
//! The custom ACP profile registry lives in the closed path `~/.nexus/local-acp`.
//! The registry is closed to processes inside the sandbox.
//! On Linux, bubblewrap covers the `.nexus` entry with a mount the agent cannot rename.
//! On macOS, the Seatbelt deny rule covers the entry itself. Another rule keeps the folders and links above each closed
//! path in place ([`held_places`]), and no agent can clone a folder that has a closed path in it.
//! Moving a data folder gives it a new installation ID, so its approvals need review again.
//!
//! On Linux and Windows, Claude Code gets file-tool permission rules and shell sandbox settings ([`with_claude_denies`]).
//! `sandbox.filesystem.denyRead` closes the protected paths, and `allowRead` reopens the readable and writable folders.
//! `denyWrite` and file-tool rules protect read-only folders and closed folders with no reopened children.
//! The secrets folder gets only the sandbox rule: a `Read` deny rule also covers the file commands
//! Claude Code recognises in Bash, and no allow rule beats a deny, so it would block the agent's own secret.
//!
//! ## What the sandbox does not cover
//!
//! The sandbox limits access to the Nexus sign-in and CLI files.
//! On Linux and macOS, it also limits access to selected background service files and sockets.
//! On those systems, it limits reads of secrets requested by other sessions.
//! Files outside protected paths remain writable under the user's normal permissions.
//! These include files that other programs run later, such as shell startup files, Git hooks and autostart entries.
//! Copies of the session store made before a layout change remain readable.
//! Transcripts and the memory store outside protected paths remain readable and writable.
//! On Linux, the session store's SQLite files that appear after launch stay reachable, as other closed files do.
//! With `NEXUS_DESKTOP_AGENT_EMPTY_CLI_CONFIG` on, Desktop keeps its Nexus agent config and model
//! context under `~/.nexus/desktop-agent-state`. The sandbox closes this folder and its parent.
//! The first launch keeps legacy model context only when the sandbox is off.
//! The legacy files stay in place.
//! With that setting off, a custom `NEXUS_CONFIG` outside the closed folders remains accessible.
//! The agent's saved sessions beside that config also remain accessible.
//! On Windows, the sandbox does not protect the parent folder of the agent state.
//! Protection of the parents of the other closed Windows folders is not verified.
//!
//! Desktop leaves the sandbox off by default.
//! With the sandbox on, Nexus's agent uses the protected installation directory and skips CLI candidates on `PATH`.
//! Nexus refuses CLI installations outside a direct child of the home folder while the sandbox is on.
//! With the switch on, Desktop stops a launch that needs this sandbox if the system's sandbox tool cannot run.
//! Agent checks, sign-in, sign-out and updates follow the same platform and agent exceptions as sessions.
//! On Linux and macOS, every session's secrets folder stays closed during probes.
//! Desktop blocks cloud account approval on Windows while the agent sandbox is on.
//!
//! On Linux and macOS, agent-written commands and agent-opened shells use the session's Desktop sandbox.
//! On Windows, sandboxed agents run commands with their own tools inside the sandbox.
//! Commands the person writes or edits and shells they open run outside it.
//! Agents in the Desktop sandbox cannot send input to those processes.
//! Nexus's own agent runs outside the sandbox and is unavailable through orchestration from sandboxed sessions.
//! The sandbox closes the Desktop service token and outside access grants, and on Linux and macOS its socket.
//! The window and the service must use the same sandbox setting.
//! The first sandboxed launch asks clients to approve outside access again. Existing grants stay in place.
//! Stop a running protected Desktop service before opening an older app.
//! On Linux and macOS, Desktop outside access uses a separate socket from the background service.
//! `nexus sessions send` needs a separate client grant and the session's own send token.
//! Use `inbox_send` to send messages from inside the session.
//! On Linux, the display server remains accessible.
//! On Linux, runtime bus, systemd, keyring, and `~/.dbus` paths can stay reachable if they appear after launch.
//! The same applies to legacy service paths and outside access grants in the Desktop data folder.
//! On Linux, replacing a covered host file can remove its cover in a running sandbox.
//! Use real paths for closed folders when Desktop refuses a folder with a user-controlled link.
//! Set `XDG_CONFIG_HOME` to the real configuration parent if its path contains such a link.
//! The pinned parents are separate Linux mounts, so cross-mount renames and hard links into `~/.config` fail.
//! Other local sockets remain reachable, including uncovered bus addresses when Desktop uses another sign-in store.
//! Desktop does not check for sign-ins left in the keyring by an earlier setup.
//! The CLI cannot save its usual config, logs, or sign-in under `~/.nexus` from inside the sandbox.
//! On Linux, writes to its masked state land in a temporary filesystem and are lost.
//! Requested-secret folders remain readable on Windows.
//! Sandboxed Windows agents can still read the user's Credential Manager.
//! On macOS, Codex keeps its own sandbox ([`left_out`]).
//! On macOS, Desktop launch settings turn off Claude Code's Bash sandbox unless managed policy requires it.
//! When Claude Code's sandbox is off, its own network and file rules do not apply.
//! Desktop refuses Claude Code sessions when local managed settings require its Bash sandbox.
//! Shell commands may fail when Claude Code requires its sandbox through remote settings Desktop cannot read.
//! Desktop checks recognized cached policy and does not evaluate Claude Code's managed policy helper.
//! Shared terminals and orchestration for the macOS Codex exception run without the Desktop sandbox.
//! On macOS, sandboxed sessions can reach exempt agents, which can reach Nexus.
//! A computer can apply this policy to queued sessions only when it knows the local session that started the tree.
//! On macOS, agent processes that left their group can outlive a Desktop crash while the background service is off.

pub mod folders;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use nexus_workbench::agent_sandbox::Policy;
use nexus_workbench::event::{SessionAgent, SessionKind};

/// The switch: `on`, `1` or `true`. Off, which is the default, agents start as before.
pub const FLAG: &str = "NEXUS_DESKTOP_AGENT_SANDBOX";

/// Whether [`FLAG`] is on in this process, read once, so every launch of a run agrees.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_on(std::env::var(FLAG).ok().as_deref()))
}

fn flag_on(value: Option<&str>) -> bool {
    value.is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "on" | "1" | "true"))
}

/// The app's config folder's name (`crate::settings::APP_IDENTIFIER`).
const APP_FOLDER: &str = crate::settings::APP_IDENTIFIER;

/// The system a plan is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Linux,
    Windows,
}

impl Os {
    pub fn this() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// Filesystem access for a sandboxed agent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(windows, derive(serde::Serialize, serde::Deserialize))]
pub struct Plan {
    /// Folders closed, with everything in them.
    pub closed: Vec<PathBuf>,
    /// Folders inside a closed one that stay open, for reading and writing.
    pub open: Vec<PathBuf>,
    /// Folders inside a closed one that stay readable and executable.
    pub read_only: Vec<PathBuf>,
    /// Single files and sockets closed.
    pub files: Vec<PathBuf>,
    /// Linux runtime folders closed after the open binds.
    pub runtime_dirs: Vec<PathBuf>,
}

/// Whether `agent` starts outside the sandbox on `os`. macOS does not start a Seatbelt sandbox inside another, and
/// Codex runs each shell command under a Seatbelt profile of its own: inside this one, none would start. So Codex on
/// macOS keeps only its own sandbox.
pub fn left_out(os: Os, agent: SessionAgent) -> bool {
    os == Os::Mac && agent == SessionAgent::Codex
}

/// The policy for `agent` on `os`. Nexus's own agent runs outside the sandbox.
pub fn sandbox_policy(enabled: bool, os: Os, agent: SessionAgent) -> Policy {
    if !enabled || agent.kind() == SessionKind::Nexus || left_out(os, agent) {
        Policy::Exempt
    } else {
        Policy::Desktop
    }
}

/// The policy for `agent` in this process, on this system.
pub fn this_policy(agent: SessionAgent) -> Policy {
    sandbox_policy(enabled(), Os::this(), agent)
}

/// The folder where the desktop app keeps the secrets a person types into a `request_secret` card, one folder per
/// session. It sits directly in `home`, so a closed sandbox covers it as a mount point that the agent cannot rename.
pub fn secrets_base(home: &Path) -> PathBuf {
    home.join(".nexus-secrets")
}

/// The plan for `os`. `env` reads this process's environment. `sealed` names the Windows sealed vault folder.
/// `keyring` says whether Linux uses the Secret Service. `linux_uid` gives the effective UID for the default runtime path.
/// On macOS and Linux, `session` is the only folder left open in [`secrets_base`].
pub fn plan(
    os: Os,
    home: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    sealed: Option<&Path>,
    keyring: bool,
    session: Option<&Path>,
    linux_uid: Option<u32>,
) -> Plan {
    // `/`-rooted counts too, so a plan for another system reads the same on this one (its tests).
    let absolute = |name: &str| {
        env(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() || path.has_root())
    };
    let nexus = home.join(".nexus");
    let mut plan = Plan {
        open: vec![nexus.join("pages")],
        read_only: ["bin", "lib"].map(|name| nexus.join(name)).to_vec(),
        closed: vec![nexus],
        ..Plan::default()
    };
    match os {
        Os::Linux => {
            let config = absolute("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
            plan.closed.push(config.join(APP_FOLDER));
            let default_runtime = linux_uid.map(|uid| PathBuf::from(format!("/run/user/{uid}")));
            let runtime = absolute("XDG_RUNTIME_DIR").filter(|dir| default_runtime.as_ref() != Some(dir));
            for dir in default_runtime.into_iter().chain(runtime) {
                plan.files.push(dir.join("bus"));
                plan.runtime_dirs.push(dir.join("systemd"));
                if keyring {
                    plan.runtime_dirs.push(dir.join("keyring"));
                }
            }
            plan.runtime_dirs.push(home.join(".dbus"));
        }
        Os::Windows => plan.closed.extend(sealed.map(Path::to_path_buf)),
        Os::Mac => {}
    }
    if matches!(os, Os::Mac | Os::Linux) {
        plan.closed.push(secrets_base(home));
        plan.open.extend(session.map(Path::to_path_buf));
    }
    plan
}

/// Keep each reopened folder at its relative path under the resolved closed owner.
/// Reopened folders cannot overlap another closed folder. Bubblewrap applies runtime masks after the binds.
pub fn without_escaping_open(plan: &Plan, resolve: &dyn Fn(&Path) -> Option<PathBuf>) -> (Plan, Vec<PathBuf>) {
    let real = |path: &Path| resolve(path).unwrap_or_else(|| path.to_path_buf());
    let closed: Vec<(&PathBuf, PathBuf)> = plan.closed.iter().map(|dir| (dir, real(dir))).collect();
    let runtime: Vec<PathBuf> = plan.runtime_dirs.iter().map(|dir| real(dir)).collect();
    let resolved = |dirs: &[PathBuf]| dirs.iter().map(|dir| real(dir)).collect::<Vec<_>>();
    let open = resolved(&plan.open);
    let read_only = resolved(&plan.read_only);
    let reopened = || {
        plan.open
            .iter()
            .chain(&plan.read_only)
            .zip(open.iter().chain(&read_only))
    };
    let stays = |dir: &PathBuf, at: &PathBuf| {
        let Some((original, owner)) = closed.iter().find(|(closed, _)| dir.starts_with(closed)) else {
            return false;
        };
        dir.strip_prefix(original)
            .is_ok_and(|relative| !relative.as_os_str().is_empty() && owner.join(relative) == *at)
            && runtime.iter().all(|dir| !at.starts_with(dir))
            && closed.iter().all(|(other, other_at)| {
                !other_at.starts_with(at) && (!at.starts_with(other_at) || dir.starts_with(other))
            })
            && reopened().all(|(other, other_at)| other == dir || !other_at.starts_with(at))
    };
    let mut dropped = Vec::new();
    let mut keep = |(dir, at): (&PathBuf, &PathBuf)| {
        if stays(dir, at) {
            Some(dir.clone())
        } else {
            dropped.push(dir.clone());
            None
        }
    };
    (
        Plan {
            open: plan.open.iter().zip(&open).filter_map(&mut keep).collect(),
            read_only: plan.read_only.iter().zip(&read_only).filter_map(keep).collect(),
            ..plan.clone()
        },
        dropped,
    )
}

/// A Seatbelt string: the path between quotes, with `\` and `"` escaped.
fn seatbelt_string(path: &Path) -> String {
    let text = path.to_string_lossy();
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The Seatbelt profile for `plan`: all allowed, the closed folders and files denied, the open folders allowed again
/// (a later rule wins). Seatbelt matches paths, so the last rules keep each path of `held` ([`held_places`]) where it is.
pub fn seatbelt_profile(plan: &Plan, held: &BTreeSet<PathBuf>) -> String {
    let mut profile = String::from("(version 1)\n(allow default)\n");
    let filters: Vec<String> = plan
        .closed
        .iter()
        .map(|dir| format!("(subpath {})", seatbelt_string(dir)))
        .chain(
            plan.files
                .iter()
                .map(|file| format!("(literal {})", seatbelt_string(file))),
        )
        .collect();
    if !filters.is_empty() {
        // A second name (a hard link) or a clone would be the same content at a path that no rule here names. Both are
        // operations of their own.
        profile.push_str(&format!(
            "(deny file-read* file-write* file-link file-clone\n  {})\n",
            filters.join("\n  ")
        ));
    }
    // Seatbelt checks connections to Unix sockets separately from file access.
    let sockets = plan
        .files
        .iter()
        .map(|path| format!("(remote unix-socket (path-literal {}))", seatbelt_string(path)))
        .chain(
            plan.closed
                .iter()
                .filter(|dir| dir.ends_with(".nexus"))
                .map(|dir| format!("(remote unix-socket (subpath {}))", seatbelt_string(&dir.join("run")))),
        )
        .collect::<Vec<_>>();
    if !sockets.is_empty() {
        profile.push_str(&format!("(deny network-outbound\n  {})\n", sockets.join("\n  ")));
    }
    // A second name for a read-only file could be written to, so those folders allow only a clone.
    for (dirs, operations) in [
        (&plan.open, "file-read* file-write* file-link file-clone"),
        (&plan.read_only, "file-read* file-clone"),
    ] {
        if dirs.is_empty() {
            continue;
        }
        let paths: Vec<String> = dirs
            .iter()
            .map(|dir| format!("(subpath {})", seatbelt_string(dir)))
            .collect();
        profile.push_str(&format!("(allow {operations}\n  {})\n", paths.join("\n  ")));
    }
    // A clone of a folder copies all that is in it, and the system asks only about the folder itself.
    let above: BTreeSet<&Path> = plan
        .closed
        .iter()
        .chain(&plan.files)
        .flat_map(|path| path.ancestors().skip(1))
        .filter(|folder| folder.parent().is_some())
        .collect();
    let held = held.iter().map(PathBuf::as_path).collect();
    for (operation, paths) in [("file-write-unlink", held), ("file-clone", above)] {
        if paths.is_empty() {
            continue;
        }
        let paths: Vec<String> = paths
            .iter()
            .map(|path| format!("(literal {})", seatbelt_string(path)))
            .collect();
        profile.push_str(&format!("(deny {operation}\n  {})\n", paths.join("\n  ")));
    }
    profile
}

/// The places on the way to each path of `plan`: its folders, the path itself, and each link with what it leads to.
/// Each is at its real place, as Seatbelt sees it.
pub fn held_places(plan: &Plan) -> BTreeSet<PathBuf> {
    let mut held = BTreeSet::new();
    let mut ways: Vec<PathBuf> = [&plan.closed, &plan.files, &plan.open, &plan.read_only]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    while let Some(way) = ways.pop() {
        for place in way.ancestors() {
            let (Some(folder), Some(name)) = (place.parent(), place.file_name()) else {
                continue;
            };
            let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
            let place = folder.join(name);
            let link = std::fs::read_link(&place);
            if held.insert(place)
                && let Ok(target) = link
            {
                ways.push(folder.join(target));
            }
        }
    }
    held
}

/// Bubblewrap's sandbox gets its own IPC and process namespaces. It binds the file system as it is, covers each
/// closed folder with an empty tmpfs and binds readable and writable folders back before masking runtime paths.
/// List only paths that exist so bubblewrap does not create them on the host.
pub fn bwrap_args(plan: &Plan) -> Vec<String> {
    let text = |path: &Path| path.to_string_lossy().into_owned();
    // Mount the sandbox's procfs after the root bind so it covers the host's /proc.
    let mut args = [
        "--dev-bind",
        "/",
        "/",
        "--unshare-ipc",
        "--unshare-pid",
        "--proc",
        "/proc",
        "--die-with-parent",
    ]
    .map(String::from)
    .to_vec();
    let closed = &plan.closed;
    // Mount the parents in this namespace so the sandbox cannot move a closed folder's parent.
    let parents: BTreeSet<_> = closed
        .iter()
        .flat_map(|dir| dir.ancestors().skip(1))
        .filter(|parent| parent.parent().is_some() && !closed.iter().any(|dir| parent.starts_with(dir)))
        .collect();
    for parent in parents {
        args.extend(["--dev-bind".into(), text(parent), text(parent)]);
    }
    for dir in closed {
        args.extend(["--tmpfs".into(), text(dir)]);
    }
    for dir in &plan.open {
        args.extend(["--bind".into(), text(dir), text(dir)]);
    }
    for dir in &plan.read_only {
        args.extend(["--ro-bind".into(), text(dir), text(dir)]);
    }
    for dir in &plan.runtime_dirs {
        args.extend(["--tmpfs".into(), text(dir)]);
    }
    for file in &plan.files {
        args.extend(["--ro-bind".into(), "/dev/null".into(), text(file)]);
    }
    args
}

/// Explicit Windows access entries. An explicit entry takes precedence over inherited entries.
#[derive(Clone, Copy)]
pub enum WindowsAccess {
    Closed,
    Open,
    ReadExecute,
    DenyChanges,
    Owner,
    /// One closed file.
    ClosedFile,
    /// The folder of a closed file: no new, removed or replaced file directly in it. Its subfolders stay as they are.
    HeldFolder,
    /// [`Self::Owner`] for one file or folder, without what is in it.
    OwnerHere,
}

impl WindowsAccess {
    // icacls argument, icacls rights, and their Windows access mask in SDDL.
    fn entry(self) -> (&'static str, &'static str, u32) {
        match self {
            Self::Closed | Self::ClosedFile => ("/deny", "F", 0x1f01ff),
            // Without the last two, a restricted process could give itself the first two back.
            Self::HeldFolder => ("/deny", "WD,DC,WDAC,WO", 0x0c0042),
            Self::Open => ("/grant", "M", 0x1301bf),
            Self::ReadExecute => ("/grant:r", "RX", 0x1200a9),
            // The restricted token also carries the user's SIDs. A reduced grant alone cannot take
            // away their write access. Deny changes without denying rights shared by read and write.
            Self::DenyChanges => ("/deny", "DE,DC,WDAC,WO,WD,AD,WEA,WA", 0x0d0156),
            // An explicit OWNER RIGHTS entry replaces the filesystem's implicit owner grant.
            Self::Owner | Self::OwnerHere => ("/grant:r", "F", 0x1f01ff),
        }
    }

    fn sid(self) -> (&'static str, &'static str) {
        match self {
            Self::Owner | Self::OwnerHere => ("S-1-3-4", "OW"),
            _ => ("S-1-5-12", "RC"),
        }
    }

    /// Whether what is in the folder gets the entry too.
    fn inherited(self) -> bool {
        !matches!(self, Self::ClosedFile | Self::HeldFolder | Self::OwnerHere)
    }
}

/// Apply a Windows access entry.
pub fn icacls_args(dir: &Path, access: WindowsAccess) -> Vec<String> {
    let (verb, rights, _) = access.entry();
    let (sid, _) = access.sid();
    let inherit = if access.inherited() { "(OI)(CI)" } else { "" };
    vec![
        dir.to_string_lossy().into_owned(),
        verb.into(),
        format!("*{sid}:{inherit}({rights})"),
    ]
}

/// Counts exact, explicit entries in a DACL saved by `icacls /save`. SDDL uses stable SID aliases.
pub fn icacls_entry_count(dacl: &str, access: WindowsAccess) -> usize {
    let (verb, _, mask) = access.entry();
    let (sid, alias) = access.sid();
    let kind = if verb == "/deny" { "D" } else { "A" };
    dacl.split('(')
        .skip(1)
        .filter(|ace| {
            let Some((ace, _)) = ace.split_once(')') else {
                return false;
            };
            let fields = ace.split(';').collect::<Vec<_>>();
            let [actual, flags, rights, "", "", trustee] = fields.as_slice() else {
                return false;
            };
            *actual == kind
                && if access.inherited() {
                    matches!(*flags, "OICI" | "CIOI")
                } else {
                    flags.is_empty()
                }
                && matches!(*trustee, value if value == sid || value == alias)
                && sddl_access_mask(rights) == Some(mask)
        })
        .count()
}

fn sddl_access_mask(rights: &str) -> Option<u32> {
    if let Some(hex) = rights.strip_prefix("0x") {
        return u32::from_str_radix(hex, 16).ok();
    }
    // Windows also emits named bits for file ACLs. The directory service names use the same low bits.
    rights.as_bytes().chunks(2).try_fold(0, |mask, right| {
        let bit = match right {
            b"FA" => 0x1f01ff,
            b"FR" => 0x120089,
            b"FW" => 0x120116,
            b"FX" => 0x1200a0,
            b"SD" => 0x10000,
            b"RC" => 0x20000,
            b"WD" => 0x40000,
            b"WO" => 0x80000,
            b"CC" => 0x001,
            b"DC" => 0x002,
            b"LC" => 0x004,
            b"SW" => 0x008,
            b"RP" => 0x010,
            b"WP" => 0x020,
            b"DT" => 0x040,
            b"LO" => 0x080,
            b"CR" => 0x100,
            _ => return None,
        };
        Some(mask | bit)
    })
}

pub fn icacls_has_entry(dacl: &str, access: WindowsAccess) -> bool {
    icacls_entry_count(dacl, access) != 0
}

/// Claude Code's sandbox path for `path`: `~/`-relative under `home`, absolute elsewhere, with `/` separators.
fn claude_sandbox_path(path: &Path, home: &Path) -> String {
    let slashes = |path: &Path| {
        path.components()
            .filter_map(|part| match part {
                std::path::Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                std::path::Component::Prefix(prefix) => {
                    Some(prefix.as_os_str().to_string_lossy().trim_end_matches(':').to_string())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/")
    };
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", slashes(rest)),
        Err(_) => format!("/{}", slashes(path)),
    }
}

/// Adds each of `items` to the JSON array at `keys` in `settings`, made when missing, without doubles.
fn add_to(settings: &mut serde_json::Value, keys: &[&str], items: Vec<serde_json::Value>) {
    let mut at = settings;
    for key in keys {
        let Some(object) = at.as_object_mut() else { return };
        at = object.entry(*key).or_insert_with(|| serde_json::json!({}));
    }
    if at.as_object().is_some_and(serde_json::Map::is_empty) {
        *at = serde_json::json!([]);
    }
    let Some(list) = at.as_array_mut() else { return };
    for item in items {
        if !list.contains(&item) {
            list.push(item);
        }
    }
}

/// Claude Code's file-tool rule: `~/`-relative under `home`, `//`-absolute elsewhere.
fn claude_rule(tool: &str, dir: &Path, home: &Path) -> String {
    let path = claude_sandbox_path(dir, home);
    if path.starts_with("~/") {
        format!("{tool}({path}/**)")
    } else {
        format!("{tool}(/{path}/**)")
    }
}

/// Adds path restrictions to Claude Code's inline `--settings` for its file tools and shell sandbox.
/// The secrets base and its aliases in `shell_only` get only the sandbox deny.
/// Claude Code can then read the session's own secret in its shell.
pub fn with_claude_denies(args: &mut Vec<String>, plan: &Plan, home: &Path, shell_only: &[PathBuf]) {
    if plan.closed.is_empty() && plan.runtime_dirs.is_empty() && plan.files.is_empty() && plan.read_only.is_empty() {
        return;
    }
    let secrets = secrets_base(home);
    let reopened = || plan.open.iter().chain(&plan.read_only);
    let write_denied = || {
        plan.read_only.iter().chain(
            plan.closed
                .iter()
                .filter(|dir| !reopened().any(|open| open.starts_with(dir))),
        )
    };
    let rules: Vec<serde_json::Value> = plan
        .closed
        .iter()
        .chain(&plan.runtime_dirs)
        .filter(|dir| **dir != secrets && !shell_only.contains(dir))
        .map(|dir| claude_rule("Read", dir, home))
        .chain(
            write_denied()
                .filter(|dir| **dir != secrets && !shell_only.contains(dir))
                // Edit rules cover both Claude Code's Edit and Write tools.
                .map(|dir| claude_rule("Edit", dir, home)),
        )
        .map(serde_json::Value::String)
        .collect();
    let existing = args.iter().position(|arg| arg == "--settings").filter(|at| {
        args.get(at + 1)
            .is_some_and(|value| value.trim_start().starts_with('{'))
    });
    let mut settings = existing
        .and_then(|at| serde_json::from_str::<serde_json::Value>(&args[at + 1]).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    let sandbox_path = |path: &PathBuf| serde_json::Value::String(claude_sandbox_path(path, home));
    if !rules.is_empty() {
        add_to(&mut settings, &["permissions", "deny"], rules);
    }
    add_to(
        &mut settings,
        &["sandbox", "filesystem", "denyRead"],
        plan.closed
            .iter()
            .chain(&plan.runtime_dirs)
            .chain(&plan.files)
            .map(sandbox_path)
            .collect(),
    );
    add_to(
        &mut settings,
        &["sandbox", "filesystem", "allowRead"],
        reopened().map(sandbox_path).collect(),
    );
    let deny_write: Vec<_> = write_denied().map(sandbox_path).collect();
    if !deny_write.is_empty() {
        add_to(&mut settings, &["sandbox", "filesystem", "denyWrite"], deny_write);
    }
    let text = settings.to_string();
    match existing {
        Some(at) => args[at + 1] = text,
        None => args.extend(["--settings".into(), text]),
    }
}

/// One Windows command line from `args`, quoted the way the C runtime (and Rust's `std::env::args`) splits it again.
pub fn windows_command_line(args: &[String]) -> String {
    let mut line = String::new();
    for (index, arg) in args.iter().enumerate() {
        if index > 0 {
            line.push(' ');
        }
        if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\r', '"']) {
            line.push_str(arg);
            continue;
        }
        line.push('"');
        let mut backslashes = 0;
        for ch in arg.chars() {
            match ch {
                '\\' => backslashes += 1,
                '"' => {
                    line.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                    line.push('"');
                    backslashes = 0;
                }
                _ => {
                    line.extend(std::iter::repeat_n('\\', backslashes));
                    line.push(ch);
                    backslashes = 0;
                }
            }
        }
        line.extend(std::iter::repeat_n('\\', backslashes * 2));
        line.push('"');
    }
    line
}

#[cfg(test)]
#[path = "agent_sandbox_tests.rs"]
mod tests;
