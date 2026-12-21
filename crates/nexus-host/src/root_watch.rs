//! Notices when a host's folder is replaced under it.
//!
//! A cloud platform can swap a machine's home folder while the host runs. The host's open files then belong to a
//! retired copy. The live folder has fresh files that no one locked, so the app starts a second host there.
//!
//! `nexus-host serve` under systemd watches its lock file with [`replaced`]. When the folder was replaced, it exits
//! with [`REPLACED_STATUS`] and runs no shutdown: a close or an unlink by path would reach the new folder's files. The
//! system releases the host's files and lock. systemd ends the unit's processes, the agents among them, and may start
//! a host in the new folder. A host outside systemd does not watch.
//!
//! This relies on stable inode numbers, as local Linux and macOS filesystems have. A network or overlay filesystem may
//! not keep them.

use std::fs::File;
use std::io::Read as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nix::fcntl::{Flock, FlockArg};

/// How often the host compares its lock file with the one at its path.
pub const CHECK: Duration = Duration::from_secs(5);

/// The exit status of a host whose folder was replaced. Not 0, so a unit with `Restart=on-failure` starts a new host.
pub const REPLACED_STATUS: i32 = 75;

/// Why the host exits.
pub const REPLACED: &str =
    "This Nexus host's folder was replaced while it ran. It exits, so that a host in the new folder serves.";

/// The device and inode of the lock file at `path`, when this process holds it: the file is locked, and it names this
/// process. `None` when another process holds it, no one does, or it cannot be read.
pub fn own_lock(path: &Path) -> Option<(u64, u64)> {
    let file = File::open(path).ok()?;
    // A shared lock fails while a host holds the file's exclusive lock.
    let mut file = match Flock::lock(file, FlockArg::LockSharedNonblock) {
        Ok(_) => return None,
        Err((file, _)) => file,
    };
    let mut pid = String::new();
    file.read_to_string(&mut pid).ok()?;
    if pid.trim() != std::process::id().to_string() {
        return None;
    }
    let meta = file.metadata().ok()?;
    Some((meta.dev(), meta.ino()))
}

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
    match std::fs::metadata(path) {
        Ok(meta) if (meta.dev(), meta.ino()) == held => Found::Same,
        Ok(_) => Found::Other,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Found::Missing,
        Err(_) => Found::Unknown,
    }
}

/// Whether the folder was replaced, from the last two readings. One missing file alone is not enough: a rename can
/// leave the path empty for a moment.
pub fn swapped(before: Found, now: Found) -> bool {
    match now {
        Found::Other => true,
        Found::Missing => before == Found::Missing,
        Found::Same | Found::Unknown => false,
    }
}

/// Returns when the lock file at `lock` is no longer `held`. It reads the file every [`CHECK`], off the async workers.
pub async fn replaced(lock: PathBuf, held: (u64, u64)) {
    let mut tick = tokio::time::interval(CHECK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut before = Found::Same;
    loop {
        tick.tick().await;
        let path = lock.clone();
        let now = nexus_task::spawn_blocking(move || check(&path, held))
            .await
            .unwrap_or(Found::Unknown);
        if swapped(before, now) {
            return;
        }
        before = now;
    }
}

#[cfg(test)]
#[path = "root_watch_tests.rs"]
mod tests;
