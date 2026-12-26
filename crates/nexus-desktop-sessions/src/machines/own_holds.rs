//! The messages that a rewrite in this app holds back on Gateway, kept on this computer.
//!
//! An app that closes in the middle of a rewrite leaves its holds behind, and only this app knows that they are its
//! own. After a Stop the server holds messages too, and so can the person on another device. Those are not ours to end.
//! The file has the ids of sessions and messages, never their words.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

/// Each session's messages, by Gateway's ids.
type Held = BTreeMap<String, BTreeSet<String>>;

#[derive(Default)]
pub(super) struct OwnHolds(Mutex<Kept>);

#[derive(Default)]
struct Kept {
    /// None: they last as long as the app runs.
    file: Option<PathBuf>,
    held: Held,
}

impl OwnHolds {
    /// Keeps them in `file` from now on, and reads what an earlier run left there.
    pub(super) fn keep_in(&self, file: PathBuf) {
        let left = std::fs::read(&file).ok();
        let left = left.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.held = left.unwrap_or_default();
        kept.file = Some(file);
    }

    pub(super) fn of(&self, session: &str) -> BTreeSet<String> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.held.get(session).cloned().unwrap_or_default()
    }

    pub(super) fn add(&self, session: &str, turns: &[String]) {
        self.change(|held| {
            if !turns.is_empty() {
                let of_session = held.entry(session.to_owned()).or_default();
                of_session.extend(turns.iter().cloned());
            }
        });
    }

    pub(super) fn remove(&self, session: &str, turns: &[String]) {
        self.change(|held| {
            if let Some(of_session) = held.get_mut(session) {
                of_session.retain(|turn| !turns.contains(turn));
                if of_session.is_empty() {
                    held.remove(session);
                }
            }
        });
    }

    fn change(&self, change: impl FnOnce(&mut Held)) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let before = kept.held.clone();
        change(&mut kept.held);
        if kept.held == before {
            return;
        }
        // Without the file, a hold that this run leaves behind shows as paused, and the person lets it go.
        if let Some(file) = &kept.file
            && let Err(error) = write(file, &kept.held)
        {
            log::warn!("Could not keep which queued messages this app holds: {error}");
        }
    }
}

fn write(file: &std::path::Path, held: &Held) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    nexus_desktop_core::atomic_file::write_atomic_private(file, &serde_json::to_vec(held)?)
}
