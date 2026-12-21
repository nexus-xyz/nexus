//! A host whose folder is replaced under it exits at once.
//!
//! A cloud platform can swap a machine's home folder while the host runs. The host's open files then belong to a
//! retired copy. The live folder has fresh files that no one locked, so the app starts a second host there.
//!
//! The host checks that the lock file at its path is still the one it locked. When the file is gone twice in a row,
//! or is another file, the host exits with [`REPLACED_STATUS`]. It runs no shutdown: a close or an unlink by path would
//! reach the new folder's files, such as its database's `-wal` and its sockets. The system releases the host's files
//! and lock. Under a systemd unit, systemd ends the host's agents and may start a host in the new folder. A host
//! started with `nohup` leaves its agents running.
//!
//! This relies on stable inode numbers, as local Linux and macOS filesystems have. A network or overlay filesystem may
//! not keep them.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// How often the host compares its lock file with the one at its path.
pub const CHECK: Duration = Duration::from_secs(5);

/// The exit status of a host whose folder was replaced. Not 0, so a unit with `Restart=on-failure` starts a new host.
pub const REPLACED_STATUS: i32 = 75;

/// Why the host exits.
pub const REPLACED: &str =
    "This Nexus host's folder was replaced while it ran. It exits, so that a host in the new folder serves.";

/// What the path's file is now, against the locked file `held`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    Same,
    Other,
    Missing,
    /// Unreadable for another reason. It counts as no change, so a passing error never ends the host.
    Unknown,
}

/// Reads the file at `path` and compares it with `held` (device, inode).
pub fn check(path: &Path, held: (u64, u64)) -> Found {
    use std::os::unix::fs::MetadataExt as _;
    match std::fs::metadata(path) {
        Ok(meta) if (meta.dev(), meta.ino()) == held => Found::Same,
        Ok(_) => Found::Other,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Found::Missing,
        Err(_) => Found::Unknown,
    }
}

/// Whether two readings in a row say the folder was replaced. One missing file alone is not enough: a rename can leave
/// the path empty for a moment.
pub fn replaced(before: Found, now: Found) -> bool {
    match now {
        Found::Other => true,
        Found::Missing => before == Found::Missing,
        Found::Same | Found::Unknown => false,
    }
}

/// Exits the process at once when the file at `path` is gone or is not `held`. The host calls it just before it writes
/// or removes files by path: at its start, before it binds its socket, and before its shutdown.
pub fn exit_if_replaced(path: &Path, held: (u64, u64)) {
    if matches!(check(path, held), Found::Other | Found::Missing) {
        exit();
    }
}

/// Checks the lock file every [`CHECK`], off the async workers, and exits the process when it was replaced.
pub async fn watch(lock: PathBuf, held: (u64, u64)) {
    let mut tick = tokio::time::interval(CHECK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut before = Found::Same;
    loop {
        tick.tick().await;
        let path = lock.clone();
        let Ok(now) = nexus_task::spawn_blocking(move || check(&path, held)).await else {
            continue;
        };
        if replaced(before, now) {
            exit();
        }
        before = now;
    }
}

fn exit() -> ! {
    eprintln!("nexus-host: {REPLACED}");
    std::process::exit(REPLACED_STATUS)
}

/// The exit status of a `serve` that failed with `error`. Under systemd (`under_systemd`), a host that finds another
/// host serving its folder exits with 0, so a unit with `Restart=on-failure` does not try again every few seconds.
pub fn serve_status(error: &str, under_systemd: bool) -> i32 {
    if under_systemd && error == crate::files::ALREADY_RUNNING {
        0
    } else {
        1
    }
}

#[cfg(test)]
#[path = "root_watch_tests.rs"]
mod tests;
