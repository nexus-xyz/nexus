//! The cache folder's lock across processes: a file lock in the folder (`linked::root`), beside the sign-out mark. The
//! cache gate ([`super::gate`]) and the sweep's registry ([`super::sweep`]) are per process, and two Desktops share one
//! cache folder when the single-instance check could not run. The sweep holds this lock alone from its check of the
//! mark until it lifted it; an open holds it shared while it checks the mark and opens. So no sweep removes a cache that
//! opened after another process's sweep lifted the mark.
//!
//! An open never waits for it: it runs under the cache gate, and a sweep's removal can wait on SQLite. While a sweep
//! holds it, the open answers "not now", as it does while the mark is there, and the pass tries again later.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

/// A hold on the lock, released when dropped. With no file when the lock could be taken nowhere: the folder then works
/// as it did before this lock, with the per-process gate alone.
#[must_use = "the lock is released when this is dropped"]
pub(super) struct Held {
    _file: Option<File>,
}

impl Held {
    fn locked(file: File) -> Self {
        Self { _file: Some(file) }
    }
}

/// The lock file in `root`.
fn path(root: &Path) -> PathBuf {
    root.join("cache.lock")
}

/// The lock file where the sign-out mark goes when the root takes no file: beside the root.
fn path_beside(root: &Path) -> PathBuf {
    root.with_extension("lock")
}

fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).truncate(false).write(true).open(path)
}

/// The lock file, in the root or beside it, as the sign-out mark goes.
fn file(root: &Path) -> io::Result<File> {
    std::fs::create_dir_all(root)
        .and_then(|()| open(&path(root)))
        .or_else(|_| open(&path_beside(root)))
}

fn unavailable(error: &io::Error) -> Held {
    log::warn!("project memory: the cache folder lock wasn't taken: {}", error.kind());
    Held { _file: None }
}

/// Hold the lock alone, waiting for any other holder: the sweep, on its own thread and outside the cache gate.
pub(super) fn exclusive(root: &Path) -> Held {
    match file(root).and_then(|file| file.lock().map(|()| file)) {
        Ok(file) => Held::locked(file),
        Err(error) => unavailable(&error),
    }
}

/// Hold the lock shared, without waiting: an open, under the cache gate. None while a sweep holds it.
pub(super) fn try_shared(root: &Path) -> Option<Held> {
    let file = match file(root) {
        Ok(file) => file,
        Err(error) => return Some(unavailable(&error)),
    };
    match file.try_lock_shared() {
        Ok(()) => Some(Held::locked(file)),
        Err(TryLockError::WouldBlock) => None,
        Err(TryLockError::Error(error)) => Some(unavailable(&error)),
    }
}
