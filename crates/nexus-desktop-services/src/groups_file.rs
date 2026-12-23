//! The sidebar's groups file (`project-groups.json`): one read, change and write of it at a time in the app, for every
//! window's save (`nexus-desktop-sidebar`'s `project_groups::save_at`) and an organization rename's move
//! ([`crate::org_rename`]). Without it, a save that runs while the move holds the file in memory is lost when the move
//! writes it.
//!
//! A save runs on the UI thread and the move on a background task, so a save waits for the move only
//! [`SAVE_WAIT`]. Past that it fails, as any failed save does: the window says so and keeps the change on screen. When
//! the move ends, the window reads the moved groups, applies its unsaved changes on them and saves
//! (`GroupsState::reload_with` in the desktop app). A save behind another window's save still waits for it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

/// The file's name in this build's own data folder.
pub const NAME: &str = "project-groups.json";

/// The longest a save waits for a rename's move before it fails.
pub const SAVE_WAIT: Duration = Duration::from_millis(250);

const RETRY: Duration = Duration::from_millis(5);

static WRITING: Mutex<()> = Mutex::new(());
static MOVING: AtomicBool = AtomicBool::new(false);

/// The lock as a rename's move holds it, from reading the file to writing it.
pub struct MoveLock {
    _held: MutexGuard<'static, ()>,
}

impl Drop for MoveLock {
    fn drop(&mut self) {
        MOVING.store(false, Ordering::SeqCst);
    }
}

/// Hold it for a rename's move. A save that comes meanwhile waits at most [`SAVE_WAIT`].
pub fn lock_for_move() -> MoveLock {
    let held = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    MOVING.store(true, Ordering::SeqCst);
    MoveLock { _held: held }
}

/// Hold it for a window's save. An error when a rename's move held it past [`SAVE_WAIT`].
pub fn lock_for_save() -> Result<MutexGuard<'static, ()>, String> {
    let start = Instant::now();
    loop {
        match WRITING.try_lock() {
            Ok(held) => return Ok(held),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => {
                if MOVING.load(Ordering::SeqCst) && start.elapsed() >= SAVE_WAIT {
                    return Err("The sidebar's groups are moving to the organization's new name; try again".into());
                }
                std::thread::sleep(RETRY);
            }
        }
    }
}
