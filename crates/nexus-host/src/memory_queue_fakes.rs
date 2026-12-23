//! Test fakes for [`super::ports`]: a disk a test can crash after any step, and queues that fail on cue.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use nexus_agent_memory::{ChangeQueue, PushError, QueuedChange, Uuid};

use super::ports::{Changes, Disk};

/// A queue a test can make unreadable, or stop the host right after a push (a panic, as a crash).
pub(crate) struct Flaky {
    pub(crate) queue: ChangeQueue,
    pub(crate) unreadable: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(crate) crash_after_push: bool,
}

impl Changes for Flaky {
    fn changes(&self) -> io::Result<Vec<QueuedChange>> {
        if self.unreadable.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(io::Error::other("the queue does not read"));
        }
        self.queue.changes()
    }

    fn push(&self, change: QueuedChange) -> Result<(), PushError> {
        self.queue.push_outcome(change)?;
        assert!(!self.crash_after_push, "the host stopped after the push");
        Ok(())
    }

    fn done(&self, id: Uuid) -> io::Result<()> {
        self.queue.done(id)
    }
}

/// The machine's own files, but once `armed`, the host stops (a panic, as a crash) right after its stale mark is
/// renamed into place.
pub(crate) struct StopAfterMark(pub(crate) std::sync::Arc<std::sync::atomic::AtomicBool>);

/// The machine's own files, but once `armed`, the host stops (a panic, as a crash) right before it writes its stale
/// mark, or with `clear`, right before it clears it: after whatever it did just before. While `read_fails`, the next
/// read of the mark fails, once.
pub(crate) struct StopBeforeMark {
    pub(crate) armed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(crate) clear: bool,
    pub(crate) read_fails: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl StopBeforeMark {
    fn at_mark(&self, clear: bool) {
        let armed = self.armed.load(std::sync::atomic::Ordering::SeqCst);
        assert!(
            !(armed && clear == self.clear),
            "the host stopped before a change of its stale mark"
        );
    }
}

impl Disk for StopBeforeMark {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let mark = path.file_name().is_some_and(|name| name == "memory-queue.stale");
        if mark && self.read_fails.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return Err(io::Error::other("the disk failed"));
        }
        super::ports::Files.read(path)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        // The mark `memory-queue.stale` is written as `memory-queue.partial` first.
        if path.file_name().is_some_and(|name| name == "memory-queue.partial") {
            self.at_mark(false);
        }
        super::ports::Files.create(path, bytes)
    }

    fn sync(&self, path: &Path) -> io::Result<()> {
        super::ports::Files.sync(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        super::ports::Files.rename(from, to)
    }

    fn sync_folder(&self, folder: &Path) -> io::Result<()> {
        super::ports::Files.sync_folder(folder)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        if path.file_name().is_some_and(|name| name == "memory-queue.stale") {
            self.at_mark(true);
        }
        super::ports::Files.remove(path)
    }
}

/// The machine's own files, but the stale mark cannot be written: it fails before its rename.
pub(crate) struct MarkFails;

impl Disk for MarkFails {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        super::ports::Files.read(path)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if path.file_name().is_some_and(|name| name == "memory-queue.partial") {
            return Err(io::Error::other("the disk failed"));
        }
        super::ports::Files.create(path, bytes)
    }

    fn sync(&self, path: &Path) -> io::Result<()> {
        super::ports::Files.sync(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        super::ports::Files.rename(from, to)
    }

    fn sync_folder(&self, folder: &Path) -> io::Result<()> {
        super::ports::Files.sync_folder(folder)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        super::ports::Files.remove(path)
    }
}

impl Disk for StopAfterMark {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        super::ports::Files.read(path)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        super::ports::Files.create(path, bytes)
    }

    fn sync(&self, path: &Path) -> io::Result<()> {
        super::ports::Files.sync(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        super::ports::Files.rename(from, to)?;
        let mark = to.extension().is_some_and(|extension| extension == "stale");
        assert!(
            !(mark && self.0.load(std::sync::atomic::Ordering::SeqCst)),
            "the host stopped after its stale mark"
        );
        Ok(())
    }

    fn sync_folder(&self, folder: &Path) -> io::Result<()> {
        super::ports::Files.sync_folder(folder)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        super::ports::Files.remove(path)
    }
}

/// A queue whose push renames the new queue into place, then fails, as a failed folder sync does.
pub(crate) struct SyncFails(pub(crate) ChangeQueue);

impl Changes for SyncFails {
    fn changes(&self) -> io::Result<Vec<QueuedChange>> {
        self.0.changes()
    }

    fn push(&self, change: QueuedChange) -> Result<(), PushError> {
        self.0.push(change).map_err(PushError::Refused)?;
        Err(PushError::Unsynced(
            "The note was not saved: the folder did not sync".into(),
        ))
    }

    fn done(&self, id: Uuid) -> io::Result<()> {
        self.0.done(id)
    }
}

/// A queue whose push fails before its rename, as a disk error does, and leaves the queue unreadable after.
pub(crate) struct DiskFails(pub(crate) PathBuf);

impl Changes for DiskFails {
    fn changes(&self) -> io::Result<Vec<QueuedChange>> {
        ChangeQueue::new(self.0.clone()).changes()
    }

    fn push(&self, _: QueuedChange) -> Result<(), PushError> {
        std::fs::write(&self.0, "not json").expect("spoil the queue");
        Err(PushError::Refused("The note was not saved: the disk failed".into()))
    }

    fn done(&self, id: Uuid) -> io::Result<()> {
        ChangeQueue::new(self.0.clone()).done(id)
    }
}

#[derive(Clone)]
enum Step {
    Create(PathBuf, Vec<u8>),
    Sync(PathBuf),
    Rename(PathBuf, PathBuf),
    SyncFolder(PathBuf),
    Remove(PathBuf),
}

/// A disk as POSIX promises it: a file's bytes outlive a crash only once synced, and a name only once its folder is.
#[derive(Clone, Default)]
struct Model {
    /// Each name's file, as the running machine sees it, and as the disk keeps it.
    live: BTreeMap<PathBuf, usize>,
    kept: BTreeMap<PathBuf, usize>,
    /// Each file's bytes, as the running machine sees them, and as the disk keeps them.
    files: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Model {
    fn apply(&mut self, step: &Step) {
        match step {
            Step::Create(path, bytes) => {
                self.files.push((bytes.clone(), Vec::new()));
                self.live.insert(path.clone(), self.files.len() - 1);
            }
            Step::Sync(path) => {
                if let Some(&file) = self.live.get(path) {
                    self.files[file].1 = self.files[file].0.clone();
                }
            }
            Step::Rename(from, to) => {
                if let Some(file) = self.live.remove(from) {
                    self.live.insert(to.clone(), file);
                }
            }
            // Gone from the disk too only once its folder is synced.
            Step::Remove(path) => drop(self.live.remove(path)),
            // Only the names in that folder.
            Step::SyncFolder(folder) => {
                let inside = |path: &PathBuf| path.parent() == Some(folder.as_path());
                self.kept.retain(|path, _| !inside(path));
                let live = self.live.iter().filter(|(path, _)| inside(path));
                self.kept.extend(live.map(|(path, file)| (path.clone(), *file)));
            }
        }
    }

    /// What the disk holds after the machine stops now.
    fn crashed(mut self) -> Self {
        self.live = self.kept.clone();
        for file in &mut self.files {
            file.0 = file.1.clone();
        }
        self
    }
}

/// A [`Disk`] that logs every step, so a test can see what a crash after any of them leaves.
#[derive(Default)]
pub(crate) struct CrashDisk {
    state: Mutex<(Model, Vec<Step>)>,
}

impl CrashDisk {
    fn step(&self, step: Step) {
        let mut state = self.state.lock().expect("disk");
        state.0.apply(&step);
        state.1.push(step);
    }

    /// How many steps were taken.
    pub(crate) fn steps(&self) -> usize {
        self.state.lock().expect("disk").1.len()
    }

    /// The disk a crash right after the first `steps` steps leaves.
    pub(crate) fn crashed_after(&self, steps: usize) -> CrashDisk {
        let log = self.state.lock().expect("disk").1.clone();
        let mut model = Model::default();
        log.iter().take(steps).for_each(|step| model.apply(step));
        CrashDisk {
            state: Mutex::new((model.crashed(), Vec::new())),
        }
    }
}

impl Disk for CrashDisk {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let state = self.state.lock().expect("disk");
        let file = state.0.live.get(path).ok_or(io::ErrorKind::NotFound)?;
        Ok(state.0.files[*file].0.clone())
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.step(Step::Create(path.to_path_buf(), bytes.to_vec()));
        Ok(())
    }

    fn sync(&self, path: &Path) -> io::Result<()> {
        self.step(Step::Sync(path.to_path_buf()));
        Ok(())
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.step(Step::Rename(from.to_path_buf(), to.to_path_buf()));
        Ok(())
    }

    fn sync_folder(&self, folder: &Path) -> io::Result<()> {
        self.step(Step::SyncFolder(folder.to_path_buf()));
        Ok(())
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        if !self.state.lock().expect("disk").0.live.contains_key(path) {
            return Err(io::ErrorKind::NotFound.into());
        }
        self.step(Step::Remove(path.to_path_buf()));
        Ok(())
    }
}
