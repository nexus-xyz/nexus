//! The removal a sign-out's mark asks for: at most one per cache folder at a time, on a thread of its own, and never
//! under the cache gate. The mark keeps every cache from opening while the sweep runs ([`cleanup::cleared`]), so it
//! removes without the gate. It takes the gate only to check that nothing is left and lift the mark, which reads
//! folders and opens no database.
//!
//! Only the sweep removes. A sign-out, the app's start and each open while the mark holds only ask for one
//! ([`request`]). A request while one runs makes it go round once more, so no request is lost between its last check
//! and its end. The sweep is the only one that lifts the mark, so while it sees the mark no new cache can open, and
//! nothing it removes is a newer sign-in's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use super::cleanup;
use super::engine::backoff;
use super::gate;

/// How many times a sweep tries again after a removal that failed, before it ends; the next request starts another.
const RETRIES: u32 = 5;

/// The cache folders a sweep runs for, each with whether it was asked again while it ran.
static RUNNING: LazyLock<Mutex<HashMap<PathBuf, bool>>> = LazyLock::new(Default::default);

fn running() -> MutexGuard<'static, HashMap<PathBuf, bool>> {
    RUNNING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Ask for a sweep of `root`: one starts, or the one running goes round once more.
pub(super) fn request(root: &Path) {
    {
        let mut running = running();
        if let Some(again) = running.get_mut(root) {
            *again = true;
            return;
        }
        running.insert(root.to_path_buf(), false);
    }
    let registered = Registered(root.to_path_buf());
    let spawned = std::thread::Builder::new()
        .name("project-memory-sweep".into())
        .spawn(move || run(registered));
    // A thread that didn't start drops its registration with it: the next request tries again.
    if let Err(error) = spawned {
        log::warn!("project memory: the sign-out sweep didn't start: {}", error.kind());
    }
}

/// Whether a sweep runs for `root`, for a test.
#[cfg(test)]
pub(super) fn sweeping(root: &Path) -> bool {
    running().contains_key(root)
}

/// A running sweep's place in [`RUNNING`]. Dropping it ends the registration, so a sweep that panics or returns early
/// never keeps the next request from starting one.
struct Registered(PathBuf);

impl Registered {
    /// Ends the registration, unless a request came while the sweep ran: then it stays, cleared, for one more round.
    /// Whether it ended.
    fn release(&self) -> bool {
        let mut running = running();
        match running.get_mut(&self.0) {
            Some(again) if *again => {
                *again = false;
                false
            }
            _ => {
                running.remove(&self.0);
                true
            }
        }
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        running().remove(&self.0);
    }
}

fn run(registered: Registered) {
    loop {
        if !rounds(&registered.0) {
            log::warn!("project memory: some caches could not be removed at sign-out; each sync start tries again");
        }
        if registered.release() {
            return;
        }
    }
}

/// Remove what the mark covers, trying again after each failure up to [`RETRIES`] times. Whether the cleanup ended.
fn rounds(root: &Path) -> bool {
    for attempt in 0..=RETRIES {
        if attempt > 0 {
            std::thread::sleep(retry_wait(attempt));
        }
        if !gate::locked(|| cleanup::pending(root)) {
            return true;
        }
        if cleanup::remove_all(root) == 0 && gate::locked(|| cleanup::finish(root)) {
            return true;
        }
        if attempt == 0 {
            log::warn!("project memory: some caches were not removed at sign-out; no cache opens until they are");
        }
    }
    false
}

/// The wait before retry `attempt`: the engine's backoff; a fixed second in tests, so a test sees the retry in time.
fn retry_wait(attempt: u32) -> Duration {
    if cfg!(test) {
        return Duration::from_secs(1);
    }
    backoff(attempt).unwrap_or_default()
}
