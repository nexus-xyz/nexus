//! One `nexus-host serve` per host folder, after the folder was replaced under a running host.
//!
//! A cloud platform can swap a machine's home folder while a host runs (#2180). The running host keeps its lock on the
//! retired copy, so the folder at its path has a lock that no one holds, and the app starts a second host there. Two
//! hosts then share the machine's one control connection, and the agent never starts.
//!
//! A host that starts ends every other `serve` of its folder whose lock is not the file at the lock's path
//! ([`end_replaced_hosts`]). It ends them with SIGKILL, so they run no shutdown: a shutdown closes and removes files by
//! path, and those paths now name the new folder's files. systemd then ends the rest of the old host's unit, its agents
//! among them. Only a host that holds the file at the path ends others, so a host whose own folder was replaced while it
//! started ends no one.
//!
//! A unit that restarts the old host then finds the new host serving. That start ends with status 0 ([`another_serves`]),
//! so `Restart=on-failure` does not try again every few seconds (#2189).
//!
//! It reads `/proc`, so it acts on Linux only, and it compares device and inode numbers, as local filesystems keep them.

use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use crate::files::Lock;

/// The name of the lock file in a host folder's `run` folder ([`crate::files::Paths::lock`]).
const LOCK_NAME: &str = "host.lock";

/// A `nexus-host serve` process, as `/proc` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serving {
    pub pid: i32,
    /// The host folder it serves, from its environment, as [`crate::files::Paths::from_env`] reads it.
    pub dir: PathBuf,
    /// The device and inode of the lock file it holds open.
    pub lock: (u64, u64),
}

/// The device and inode of the file at `path`.
fn identity(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

/// The hosts to end: the other hosts of `dir` whose lock is not `live`, the file at the lock's path now. None when this
/// process (`me`) does not hold `live` itself: then this host's own folder was replaced, and it is the one to go.
pub fn replaced(hosts: &[Serving], me: i32, dir: &Path, live: (u64, u64)) -> Vec<i32> {
    let holds_live = hosts.iter().any(|host| host.pid == me && host.lock == live);
    if !holds_live {
        return Vec::new();
    }
    hosts
        .iter()
        .filter(|host| host.pid != me && host.dir == dir && host.lock != live)
        .map(|host| host.pid)
        .collect()
}

/// The host folder of a process with this environment (`NUL`-separated, as `/proc/<pid>/environ` holds it).
pub fn folder(environ: &[u8]) -> Option<PathBuf> {
    let value = |name: &str| {
        environ.split(|b| *b == 0).find_map(|entry| {
            let entry = std::str::from_utf8(entry).ok()?;
            entry.strip_prefix(name)?.strip_prefix('=').filter(|v| !v.is_empty())
        })
    };
    if let Some(dir) = value(nexus_credentials::machine_key::HOST_DIR_ENV) {
        return Some(PathBuf::from(dir));
    }
    value("HOME").map(|home| Path::new(home).join(".nexus").join("host"))
}

/// Whether a command line (`/proc/<pid>/cmdline`) is `nexus-host serve`.
fn is_serve(cmdline: &[u8]) -> bool {
    let mut args = cmdline.split(|b| *b == 0);
    let program = args.next().and_then(|p| std::str::from_utf8(p).ok()).unwrap_or("");
    Path::new(program).file_name().is_some_and(|name| name == "nexus-host") && args.next() == Some(b"serve")
}

/// The lock file a process holds open: a descriptor on `…/run/host.lock`, possibly removed since.
fn held_lock(proc_dir: &Path) -> Option<(u64, u64)> {
    let fds = std::fs::read_dir(proc_dir.join("fd")).ok()?;
    fds.flatten().find_map(|fd| {
        let target = std::fs::read_link(fd.path()).ok()?;
        let target = target.to_string_lossy();
        let target = target.strip_suffix(" (deleted)").unwrap_or(&target);
        let path = Path::new(target);
        let in_run = path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name == "run");
        (in_run && path.file_name().is_some_and(|name| name == LOCK_NAME)).then(|| identity(&fd.path()))?
    })
}

/// Every `nexus-host serve` this user can read, with the lock file it holds. Another user's processes are not readable,
/// so they are never listed.
pub fn hosts() -> Vec<Serving> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let at = entry.path();
            if !is_serve(&std::fs::read(at.join("cmdline")).ok()?) {
                return None;
            }
            let dir = folder(&std::fs::read(at.join("environ")).ok()?)?;
            let lock = held_lock(&at)?;
            Some(Serving { pid, dir, lock })
        })
        .collect()
}

/// Ends the other hosts of `dir` whose folder was replaced ([`replaced`]), and says so on standard error.
pub fn end_replaced_hosts(dir: &Path, lock: &Path) {
    let Some(live) = identity(lock) else { return };
    let me = std::process::id() as i32;
    for pid in replaced(&hosts(), me, dir, live) {
        let ended = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), nix::sys::signal::Signal::SIGKILL);
        match ended {
            Ok(()) => eprintln!(
                "nexus-host: ended the host {pid}: its folder was replaced, so its lock is no longer {}",
                lock.display()
            ),
            Err(error) => eprintln!("nexus-host: could not end the host {pid} of a replaced folder: {error}"),
        }
    }
}

/// Whether another host serves the lock at `path`: its exclusive lock is held and the process id it wrote is alive. A
/// probe's shared lock is not a host.
pub fn another_serves(path: &Path) -> bool {
    let Some(pid) = Lock::holder(path) else {
        return false;
    };
    // EPERM still means the process exists.
    pid != std::process::id() as i32
        && !matches!(
            nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None),
            Err(nix::errno::Errno::ESRCH)
        )
}

/// Whether systemd started this process as its unit's main process. An inherited `INVOCATION_ID` does not say that.
pub fn started_by_systemd() -> bool {
    std::env::var("SYSTEMD_EXEC_PID")
        .ok()
        .and_then(|pid| pid.parse::<u32>().ok())
        == Some(std::process::id())
}

#[cfg(test)]
#[path = "one_host_tests.rs"]
mod tests;
