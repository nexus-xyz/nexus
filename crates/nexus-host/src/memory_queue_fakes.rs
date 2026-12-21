//! Test fakes for [`super::ports`]: a disk a test can crash after any step, and a queue whose reads fail on demand.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use nexus_agent_memory::{ChangeQueue, QueuedChange, Uuid};

use super::ports::{Changes, Disk};

#[derive(Clone)]
enum Step {
    Create(PathBuf, Vec<u8>),
    Sync(PathBuf),
    Rename(PathBuf, PathBuf),
    SyncFolder(PathBuf),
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
}

/// The real queue, whose reads fail on demand: from now, or from right after the next push.
pub(crate) struct FlakyChanges {
    pub(crate) inner: ChangeQueue,
    failing: AtomicBool,
    fail_after_push: AtomicBool,
}

impl FlakyChanges {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            inner: ChangeQueue::new(path),
            failing: AtomicBool::new(false),
            fail_after_push: AtomicBool::new(false),
        }
    }

    pub(crate) fn fail_after_push(&self) {
        self.fail_after_push.store(true, Ordering::SeqCst);
    }

    pub(crate) fn fail(&self) {
        self.failing.store(true, Ordering::SeqCst);
    }

    pub(crate) fn read_again(&self) {
        self.failing.store(false, Ordering::SeqCst);
    }
}

impl Changes for FlakyChanges {
    fn changes(&self) -> io::Result<Vec<QueuedChange>> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(io::Error::other("the queue did not read back"));
        }
        self.inner.changes()
    }

    fn push(&self, change: QueuedChange) -> Result<(), String> {
        let pushed = self.inner.push(change);
        if pushed.is_ok() && self.fail_after_push.swap(false, Ordering::SeqCst) {
            self.failing.store(true, Ordering::SeqCst);
        }
        pushed
    }

    fn done(&self, id: Uuid) -> io::Result<()> {
        self.inner.done(id)
    }
}

/// A test keeps its own handle on the queue it hands over.
impl Changes for Arc<FlakyChanges> {
    fn changes(&self) -> io::Result<Vec<QueuedChange>> {
        FlakyChanges::changes(self)
    }

    fn push(&self, change: QueuedChange) -> Result<(), String> {
        FlakyChanges::push(self, change)
    }

    fn done(&self, id: Uuid) -> io::Result<()> {
        FlakyChanges::done(self, id)
    }
}
