//! A host stops when its folder is replaced under it.
//!
//! A cloud platform can swap a machine's home folder while a host runs: the host keeps the files it opened, which now
//! belong to a retired copy, while the live folder holds fresh files that nobody locked. The app then finds no host
//! there and starts a second one, and the old host keeps answering Gateway from a folder no one else reads. So a session
//! the old host gets never starts. The host checks every [`CHECK`] that the lock file at its path is still the one it
//! locked. When it is not, the host stops with [`REPLACED`], and leaves the new folder's socket and port file alone.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::watch;

/// How often the host compares its lock file with the one at its path.
pub const CHECK: Duration = Duration::from_secs(5);

/// Why the host stopped. It is also the error `serve` returns, so the service starts a host on the new folder.
pub const REPLACED: &str =
    "This Nexus host's folder was replaced while it ran. It stops, so that a host in the new folder serves.";

/// Whether the file at `path` is the one with `held`'s device and inode. A file that is gone counts as replaced; a
/// file that cannot be read for another reason does not, so a passing error never stops the host.
pub fn same_file(path: &Path, held: (u64, u64)) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    match std::fs::metadata(path) {
        Ok(meta) => (meta.dev(), meta.ino()) == held,
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Watches `lock` until it is no longer the file `held` names, then marks `replaced` and asks the host to stop
/// (`quit`). Ends when the host stops for another reason (`quit` has no receiver left).
pub async fn watch(lock: PathBuf, held: (u64, u64), replaced: Arc<AtomicBool>, quit: watch::Sender<bool>) {
    let mut tick = tokio::time::interval(CHECK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        if quit.is_closed() {
            return;
        }
        if !same_file(&lock, held) {
            eprintln!("nexus-host: {REPLACED}");
            replaced.store(true, Ordering::SeqCst);
            let _ = quit.send(true);
            return;
        }
    }
}
