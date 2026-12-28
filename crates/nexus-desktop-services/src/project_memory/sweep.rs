//! The removal a sign-out's mark asks for: at most one per cache folder at a time, on a thread of its own, and never
//! under the cache gate. The mark keeps every cache from opening while the sweep runs ([`cleanup::cleared`]), so it
//! removes without the gate. It takes the gate only to check that nothing is left and lift the mark, which reads
//! folders and opens no database.
//!
//! Only the sweep removes. A sign-out, the app's start and each open while the mark holds only ask for one
//! ([`request`]). A request while one runs makes it go round once more, so no request is lost between its last check
//! and its end. The sweep is the only one that lifts the mark, so while it sees the mark no new cache can open, and
//! nothing it removes is a newer sign-in's. Across processes on one folder, the folder lock ([`folder_lock`]) keeps
//! this: one sweep at a time from its check to the lift, and no open meanwhile.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use super::cleanup;
use super::engine::backoff;
use super::folder_lock;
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
    let registered = Registered {
        root: root.to_path_buf(),
        held: true,
    };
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
/// never keeps the next request from starting one. Once ended, it no longer holds the place: the next sweep's
/// registration under the same folder is never its to remove.
struct Registered {
    root: PathBuf,
    held: bool,
}

impl Registered {
    /// Ends the registration, unless a request came while the sweep ran: then it stays, cleared, for one more round.
    /// Whether it ended.
    fn release(&mut self) -> bool {
        let mut running = running();
        match running.get_mut(&self.root) {
            Some(again) if *again => {
                *again = false;
                false
            }
            _ => {
                running.remove(&self.root);
                self.held = false;
                true
            }
        }
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        if self.held {
            running().remove(&self.root);
        }
    }
}

fn run(mut registered: Registered) {
    loop {
        if !rounds(&registered.root) {
            log::warn!("project memory: some caches could not be removed at sign-out; each sync start tries again");
        }
        if registered.release() {
            #[cfg(test)]
            test_events::send(&registered.root, test_events::Event::Finished);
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
        // Alone on the cache folder, in every process, from the check of the mark until it is lifted: no cache opens
        // meanwhile, and no other process's sweep lifts the mark while this one removes ([`folder_lock`]). Taken
        // outside the gate, which an open holds while it only tries the lock.
        let _alone = folder_lock::exclusive(root);
        if !gate::locked(|| cleanup::pending(root)) {
            return true;
        }
        #[cfg(test)]
        after_check(root);
        if remove_all(root) == 0 && gate::locked(|| cleanup::finish(root)) {
            return true;
        }
        if attempt == 0 {
            #[cfg(test)]
            test_events::send(root, test_events::Event::FirstAttemptFailed);
            log::warn!("project memory: some caches were not removed at sign-out; no cache opens until they are");
        }
    }
    false
}

/// [`cleanup::remove_all`], which may wait on a busy cache; a test sees when a sweep is inside it ([`removing`]).
fn remove_all(root: &Path) -> usize {
    #[cfg(test)]
    removing_now().insert(root.to_path_buf());
    let failed = cleanup::remove_all(root);
    #[cfg(test)]
    removing_now().remove(root);
    failed
}

#[cfg(test)]
static REMOVING: Mutex<std::collections::BTreeSet<PathBuf>> = Mutex::new(std::collections::BTreeSet::new());

#[cfg(test)]
fn removing_now() -> MutexGuard<'static, std::collections::BTreeSet<PathBuf>> {
    REMOVING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
type Hook = Box<dyn FnOnce() + Send>;

/// Test seam: what a sweep of a folder runs once, after it found the mark and before it removes.
#[cfg(test)]
static AFTER_CHECK: LazyLock<Mutex<HashMap<PathBuf, Hook>>> = LazyLock::new(Default::default);

#[cfg(test)]
fn after_check(root: &Path) {
    let hook = AFTER_CHECK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(root);
    if let Some(hook) = hook {
        hook();
    }
}

/// Whether a sweep of `root` is removing now, for a test.
#[cfg(test)]
pub(super) fn removing(root: &Path) -> bool {
    removing_now().contains(root)
}

/// The wait before retry `attempt`: the engine's backoff; a fixed second in tests, so a test sees the retry in time.
fn retry_wait(attempt: u32) -> Duration {
    if cfg!(test) {
        return Duration::from_secs(1);
    }
    backoff(attempt).unwrap_or_default()
}

#[cfg(test)]
pub(super) mod test_events {
    use super::{HashMap, LazyLock, Mutex, Path, PathBuf};
    use std::sync::mpsc::{self, Receiver, Sender};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(in crate::project_memory) enum Event {
        FirstAttemptFailed,
        Finished,
    }

    static OBSERVERS: LazyLock<Mutex<HashMap<PathBuf, Sender<Event>>>> = LazyLock::new(Default::default);

    pub(in crate::project_memory) fn observe(root: &Path) -> Receiver<Event> {
        let (sender, receiver) = mpsc::channel();
        OBSERVERS
            .lock()
            .expect("sweep observers")
            .insert(root.to_path_buf(), sender);
        receiver
    }

    pub(super) fn send(root: &Path, event: Event) {
        let mut observers = OBSERVERS.lock().expect("sweep observers");
        if let Some(observer) = observers.get(root) {
            let _ = observer.send(event);
        }
        if event == Event::Finished {
            observers.remove(root);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use nexus_agent_memory::project::ProjectCache;

    use super::*;

    /// #2342: two Desktops share one cache folder. A sweep that found the mark never removes a cache that opened after
    /// the other process's sweep lifted the mark: that sweep and the open wait for the folder lock.
    #[test]
    fn a_sweep_never_removes_a_cache_opened_after_another_process_lifted_the_mark() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let root = tmp.path().join("project-memory");
        let old = ProjectCache::path(&root, "gw|person|org", "prj_1");
        ProjectCache::open(&old).expect("open");
        std::fs::write(ProjectCache::sign_out_mark(&root), b"").expect("mark");
        // This process's sweep stops once it found the mark, until the test lets it go.
        let (checked, on_check) = mpsc::channel();
        let (go, wait_go) = mpsc::channel::<()>();
        AFTER_CHECK.lock().expect("seam").insert(
            root.clone(),
            Box::new(move || {
                let _ = checked.send(());
                let _ = wait_go.recv();
            }),
        );
        let this = {
            let root = root.clone();
            std::thread::spawn(move || rounds(&root))
        };
        on_check
            .recv_timeout(Duration::from_secs(10))
            .expect("the sweep found the mark");
        // The other process's sweep: unchecked, it removes the old cache and lifts the mark now.
        let (done, other_done) = mpsc::channel();
        let other = {
            let root = root.clone();
            std::thread::spawn(move || {
                let ended = rounds(&root);
                let _ = done.send(());
                ended
            })
        };
        // Give the other sweep the time to lift the mark, as it would without the folder lock.
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while ProjectCache::sign_out_pending_at(&root) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        // A new sign-in's sync opens its cache, as `Target::open` does.
        let new = ProjectCache::path(&root, "gw|person|org-2", "prj_2");
        let open = || {
            gate::locked(|| {
                cleanup::cleared(&root).map(|held| held.map(|_held| ProjectCache::open(&new).expect("open")))
            })
        };
        let first = open();
        let opened = matches!(first, Some(Ok(_)));
        let busy = matches!(&first, Some(Err(error)) if error.kind() == std::io::ErrorKind::WouldBlock);
        drop(first);
        let refused_busy = busy && other_done.try_recv().is_err();
        go.send(()).expect("let the sweep go");
        assert!(this.join().expect("this sweep"));
        assert!(other.join().expect("the other sweep"));
        assert!(!old.exists(), "the signed-out cache goes");
        assert!(
            !opened || new.exists(),
            "a cache that opened after the mark was lifted stays"
        );
        assert!(refused_busy, "the other sweep and the open waited for this sweep");
        // With both sweeps ended, the cache opens and stays.
        assert!(matches!(open(), Some(Ok(_))));
        assert!(new.exists());
    }

    /// Judge round 1: a sweep that ended its registration never removes the next sweep's, so a third request can't
    /// start a second sweep beside it.
    #[test]
    fn an_ended_sweep_never_removes_the_next_ones_registration() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let root = tmp.path().to_path_buf();
        running().insert(root.clone(), false);
        let mut first = Registered {
            root: root.clone(),
            held: true,
        };
        assert!(first.release(), "nothing asked again");
        // The next request registers before the first sweep's thread has dropped its guard.
        running().insert(root.clone(), false);
        drop(first);
        assert!(sweeping(&root), "the next sweep is still registered");
        running().remove(&root);
    }
}
