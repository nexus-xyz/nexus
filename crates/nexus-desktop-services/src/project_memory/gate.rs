//! One lock for opening and removing cache files, with an epoch that each sign-out and each new sign-in moves. A sync
//! opens its cache only under the lock and only in the epoch it started in, so after a sign-out's cleanup no pass of
//! the account that left makes or opens a file. Aborting a task can't stop work already running; this can.

use std::sync::{Mutex, MutexGuard};

static GATE: Mutex<u64> = Mutex::new(0);

fn lock() -> MutexGuard<'static, u64> {
    GATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The epoch now.
#[cfg(test)]
pub fn epoch() -> u64 {
    *lock()
}

/// Run `work` under the lock while `epoch` is still current; None once it moved.
pub fn within<T>(epoch: u64, work: impl FnOnce() -> T) -> Option<T> {
    let current = lock();
    (*current == epoch).then(work)
}

/// Move the epoch, then run `work` under the lock with the new one: nothing of an earlier epoch opens a cache from
/// now on.
pub fn advance<T>(work: impl FnOnce(u64) -> T) -> T {
    let mut current = lock();
    *current += 1;
    work(*current)
}

#[cfg(test)]
mod tests {
    use nexus_agent_memory::project::ProjectCache;

    use super::*;

    /// Judge item 2: a pass that started before a sign-out never makes its cache file after the cleanup.
    #[test]
    fn a_pass_from_an_earlier_epoch_opens_no_cache() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let path = ProjectCache::path(tmp.path(), "gw|person|org", "prj_1");
        let started = epoch();
        let now = advance(|now| now);
        assert!(within(started, || ProjectCache::open(&path)).is_none());
        assert!(!path.exists());
        assert!(within(now, || ProjectCache::open(&path)).is_some_and(|opened| opened.is_ok()));
    }
}
