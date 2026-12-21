//! The notes' copy that the agents' `recall` reads: the app's last copy (the base), with every waiting change on top.
//!
//! The base is kept on its own (`memory-copy.base.json`), and the copy is always rebuilt from it. A replay over the
//! copy itself would not do: an edit names the note it changes, so a second replay can apply an edit the app refuses.

use std::io;
use std::sync::atomic::Ordering;

use nexus_agent_memory::{CloudNotes, QueuedChange, Uuid};

use super::MemoryQueue;

impl MemoryQueue {
    /// The app's last copy, with no waiting change on top. A host from before the base was kept has its copy instead.
    pub(super) fn base(&self) -> io::Result<CloudNotes> {
        match self.disk.read(&self.base) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
            Err(error) if error.kind() == io::ErrorKind::NotFound => self.copy.copied_notes(),
            Err(error) => Err(error),
        }
    }

    fn save_base(&self, notes: &CloudNotes) -> io::Result<()> {
        let bytes = serde_json::to_vec(notes).map_err(io::Error::other)?;
        self.write_durably(&self.base, &bytes)
    }

    /// Makes the copy `base` with `changes` on top.
    pub(super) fn show(&self, base: CloudNotes, changes: &[QueuedChange]) -> io::Result<()> {
        let shown = self.copy.install_copy(&base.with_queued(changes));
        self.stale.store(shown.is_err(), Ordering::SeqCst);
        shown
    }

    /// The copy again, from the base and the queue.
    fn rebuild(&self) -> io::Result<()> {
        let changes = self.queue.changes()?;
        self.show(self.base()?, &changes)
    }

    /// Rebuilds a copy that shows less than it should. The caller holds the lock.
    pub(super) fn refresh(&self) {
        if self.stale.load(Ordering::SeqCst)
            && let Err(error) = self.rebuild()
        {
            eprintln!("nexus-host: the notes' copy still misses waiting changes: {error}");
        }
    }

    /// The app sent the fresh copy `notes`: it is the base, and the copy is it with what still waits on top. A copy
    /// from the app always takes effect, so one that withdraws notes removes them. While the waiting changes do not
    /// read, the copy is the app's alone, and the next `recall`, retry or write shows them again.
    pub(crate) fn install(&self, notes: CloudNotes) -> io::Result<()> {
        let _held = self.hold();
        let saved = self.save_base(&notes);
        let changes = match &saved {
            Ok(()) => self
                .queue
                .changes()
                .inspect_err(|error| {
                    eprintln!("nexus-host: the app's notes' copy shows no waiting change yet: {error}")
                })
                .ok(),
            Err(_) => None,
        };
        match changes {
            Some(changes) => self.show(notes, &changes)?,
            None => {
                self.copy.install_copy(&notes)?;
                self.stale.store(true, Ordering::SeqCst);
            }
        }
        saved
    }

    /// Rebuilds the copy from the base and the queue: at host start, after a crash in any write. A host from before the
    /// base was kept takes its copy as the base, once.
    pub(crate) fn repair(&self) -> io::Result<()> {
        let _held = self.hold();
        if let Err(error) = self.disk.read(&self.base)
            && error.kind() == io::ErrorKind::NotFound
        {
            self.save_base(&self.copy.copied_notes()?)?;
        }
        self.rebuild()
    }

    /// The app is done with change `done`: it goes into the base before it leaves the queue, so the copy keeps
    /// showing it until the app's next copy. A crash in between shows it twice, which leaves the note as it was.
    pub(super) fn fold(&self, done: Uuid) -> io::Result<()> {
        let changes = self.queue.changes()?;
        if let Some(change) = changes.iter().find(|change| change.id == done) {
            self.save_base(&self.base()?.with_queued(std::slice::from_ref(change)))?;
        }
        Ok(())
    }
}
