//! One `nexus-host serve` per host folder, after the folder was replaced under a running host. Linux only: it reads
//! `/proc`.
//!
//! A cloud platform can swap a machine's home folder while a host runs (#2180). The running host keeps its lock on the
//! retired copy, so the folder at its path has a lock that no one holds, and the app starts a second host there. Two
//! hosts then share the machine's one control connection, and the agent never starts.
//!
//! A host that has just taken its lock, before it opens anything else in its folder, ends every other `serve` of its
//! folder whose lock is not the file at the lock's path ([`end_replaced_hosts`]). It ends them with SIGKILL, so they
//! run no shutdown: a shutdown closes and removes files by path, and those paths now name the new folder's files.
//! systemd then ends the rest of the old host's unit, its agents among them. Only a host that holds the file at the
//! path ends others, so a host whose own folder was replaced while it started ends no one. Each process is held by a
//! pidfd before it is read, so the signal reaches that process or none.
//!
//! A unit that restarts the old host then finds the new host serving. That start ends with status 0 when a host holds
//! the lock and answers (`main.rs`), so `Restart=on-failure` does not try again every few seconds (#2189).
//!
//! It compares device and inode numbers, as local filesystems keep them.

use std::fs::File;
use std::io::Read as _;
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

/// The name of the lock file in a host folder's `run` folder ([`crate::files::Paths::lock`]).
const LOCK_NAME: &str = "host.lock";

/// How long a host waits, in all, for the hosts it ended to exit, so their locks in its folder are free.
const ENDED_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// A `nexus-host serve` process, as `/proc` shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serving {
    pub pid: i32,
    /// The host folder it serves: absolute, with links resolved where the folder exists.
    pub dir: PathBuf,
    /// The device and inode of the lock file it holds open.
    pub lock: (u64, u64),
}

fn identity(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

/// `dir` from a process whose working folder is `cwd`, absolute and with links resolved, so two spellings of one
/// folder compare equal.
pub fn resolved(cwd: &Path, dir: &Path) -> PathBuf {
    let absolute = cwd.join(dir);
    std::fs::canonicalize(&absolute).unwrap_or(absolute)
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

/// A variable of an environment (`NUL`-separated, as `/proc/<pid>/environ` holds it), when it is not empty.
fn variable<'a>(environ: &'a [u8], name: &str) -> Option<&'a str> {
    environ.split(|b| *b == 0).find_map(|entry| {
        let entry = std::str::from_utf8(entry).ok()?;
        entry.strip_prefix(name)?.strip_prefix('=').filter(|v| !v.is_empty())
    })
}

/// The host folder of a process with this environment, as [`crate::files::Paths::from_env`] reads it, resolved
/// ([`resolved`]). A relative folder is read from the folder the process started in: its `PWD`, a path that a later
/// swap does not rename, else `cwd`, where it is now.
pub fn folder(environ: &[u8], cwd: &Path) -> Option<PathBuf> {
    let dir = match variable(environ, nexus_credentials::machine_key::HOST_DIR_ENV) {
        Some(dir) => PathBuf::from(dir),
        None => Path::new(variable(environ, "HOME")?).join(".nexus").join("host"),
    };
    let start = variable(environ, "PWD").map(Path::new).filter(|pwd| pwd.is_absolute());
    Some(resolved(start.unwrap_or(cwd), &dir))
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

/// A `serve` process, held by a pidfd taken before its `/proc` entry is read. Were the process gone and its id reused
/// in between, the pidfd still names the gone process, and a signal through it reaches no one.
fn inspect(pid: i32) -> Option<(Serving, OwnedFd)> {
    let at = Path::new("/proc").join(pid.to_string());
    let pidfd = pidfd_open(Pid::from_raw(pid)?, PidfdFlags::empty()).ok()?;
    if !is_serve(&std::fs::read(at.join("cmdline")).ok()?) {
        return None;
    }
    let cwd = std::fs::read_link(at.join("cwd")).ok()?;
    let dir = folder(&std::fs::read(at.join("environ")).ok()?, &cwd)?;
    let lock = held_lock(&at)?;
    Some((Serving { pid, dir, lock }, pidfd))
}

/// Every `nexus-host serve` this user can read. Another user's processes are not readable, so they are never listed.
fn hosts() -> Vec<(Serving, OwnedFd)> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| inspect(entry.file_name().to_str()?.parse().ok()?))
        .collect()
}

/// Ends the other hosts of `dir` whose folder was replaced ([`replaced`]), says so on standard error, and waits for them
/// to exit. Call it once this host holds the lock at `lock`.
pub fn end_replaced_hosts(dir: &Path, lock: &Path) {
    let Some(live) = identity(lock) else { return };
    let found = hosts();
    // The folder was replaced while this host looked: it may itself be the old one now.
    if identity(lock) != Some(live) {
        return;
    }
    let me = std::process::id() as i32;
    let listed: Vec<Serving> = found.iter().map(|(host, _)| host.clone()).collect();
    if !listed.iter().any(|host| host.pid == me) {
        // No pidfd (Linux before 5.3, or a sandbox that refuses it), or no `/proc`: hosts stay as they are.
        eprintln!("nexus-host: could not read its own process, so it cannot end a host whose folder was replaced");
        return;
    }
    let Ok(cwd) = std::env::current_dir() else { return };
    let start = std::env::var_os("PWD")
        .map(PathBuf::from)
        .filter(|pwd| pwd.is_absolute());
    let ends = replaced(&listed, me, &resolved(start.as_deref().unwrap_or(&cwd), dir), live);
    let mut ended = Vec::new();
    for (host, pidfd) in found.into_iter().filter(|(host, _)| ends.contains(&host.pid)) {
        match pidfd_send_signal(&pidfd, Signal::KILL) {
            Ok(()) => {
                eprintln!(
                    "nexus-host: ended the host {}: its folder was replaced, so its lock is no longer {}",
                    host.pid,
                    lock.display()
                );
                ended.push((host.pid, pidfd));
            }
            Err(error) => eprintln!(
                "nexus-host: could not end the host {} of a replaced folder: {error}",
                host.pid
            ),
        }
    }
    // One deadline for all of them. A host still there after it fails on its store lock, as it did before.
    let deadline = std::time::Instant::now() + ENDED_WAIT;
    for (pid, pidfd) in &ended {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let wait = rustix::event::Timespec {
            tv_sec: left.as_secs() as i64,
            tv_nsec: i64::from(left.subsec_nanos()),
        };
        // A pidfd turns readable when its process exits.
        let mut poll = [rustix::event::PollFd::new(pidfd, rustix::event::PollFlags::IN)];
        if !matches!(rustix::event::poll(&mut poll, Some(&wait)), Ok(1..)) {
            eprintln!("nexus-host: the host {pid} it ended has not exited yet");
        }
    }
}

/// The host that holds the lock at `path`, read through one descriptor: its process id and the lock file's device and
/// inode. The file at the path is locked exclusively and names a live process other than this one. A probe's shared
/// lock is not a host.
pub fn holder(path: &Path) -> Option<(i32, (u64, u64))> {
    let mut file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let held = (meta.dev(), meta.ino());
    if identity(path) != Some(held) {
        return None;
    }
    match file.try_lock_shared() {
        Err(std::fs::TryLockError::WouldBlock) => {}
        _ => return None,
    }
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    let pid: i32 = text.trim().parse().ok()?;
    let alive = !matches!(
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None),
        Err(nix::errno::Errno::ESRCH)
    );
    (pid != std::process::id() as i32 && alive).then_some((pid, held))
}

/// Whether systemd started this process as its unit's main process. An inherited `INVOCATION_ID` does not say that.
/// systemd sets `SYSTEMD_EXEC_PID` from version 248; an older one never matches, and the host fails as before.
pub fn started_by_systemd() -> bool {
    std::env::var("SYSTEMD_EXEC_PID")
        .ok()
        .and_then(|pid| pid.parse::<u32>().ok())
        == Some(std::process::id())
}

#[cfg(test)]
#[path = "one_host_tests.rs"]
mod tests;
