//! The two things a [`MemoryQueue`](super::MemoryQueue) keeps on disk, each behind a seam, so a test can make a read
//! fail or stop the machine between two steps of a write.

use std::io;
use std::path::Path;

use nexus_agent_memory::{ChangeQueue, PushError, QueuedChange, Uuid};

/// The changes that wait for the app: `nexus_agent_memory::ChangeQueue` on disk.
pub(crate) trait Changes: Send + Sync {
    fn changes(&self) -> io::Result<Vec<QueuedChange>>;
    fn push(&self, change: QueuedChange) -> Result<(), PushError>;
    fn done(&self, id: Uuid) -> io::Result<()>;
}

impl Changes for ChangeQueue {
    fn changes(&self) -> io::Result<Vec<QueuedChange>> {
        ChangeQueue::changes(self)
    }

    fn push(&self, change: QueuedChange) -> Result<(), PushError> {
        ChangeQueue::push_outcome(self, change)
    }

    fn done(&self, id: Uuid) -> io::Result<()> {
        ChangeQueue::done(self, id)
    }
}

/// The steps that replace a small file, each its own call.
pub(crate) trait Disk: Send + Sync {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    /// Creates `path` with `bytes`. They may still be only in memory.
    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Puts `path`'s bytes on the disk.
    fn sync(&self, path: &Path) -> io::Result<()>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Puts `folder`'s file names on the disk, so a rename in it outlives a crash.
    fn sync_folder(&self, folder: &Path) -> io::Result<()>;
    fn remove(&self, path: &Path) -> io::Result<()>;
}

/// The machine's own files.
pub(crate) struct Files;

impl Disk for Files {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(path, bytes)
    }

    fn sync(&self, path: &Path) -> io::Result<()> {
        std::fs::OpenOptions::new().write(true).open(path)?.sync_all()
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    /// Windows opens no folder as a file to sync it ("Access is denied"), so there the folder is not synced.
    #[cfg(unix)]
    fn sync_folder(&self, folder: &Path) -> io::Result<()> {
        std::fs::File::open(folder)?.sync_all()
    }

    #[cfg(not(unix))]
    fn sync_folder(&self, _folder: &Path) -> io::Result<()> {
        Ok(())
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }
}
