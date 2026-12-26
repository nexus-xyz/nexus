//! Changes for an app that showed a note a while ago: an agent, the CLI or another app can write the same note
//! meanwhile. Each change here names what the person saw, and the store refuses it when that is not there any more.

use std::io;
use std::time::UNIX_EPOCH;

use uuid::Uuid;

use crate::{Destination, Entry, Scope, Store, hash, read_dir_if_present, remove, valid_text};

/// One change of one note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteChange {
    Edit(String),
    /// Keeps the note's ID, date and source.
    Move(Destination),
    /// The copy has a new ID, and keeps the rest.
    Copy(Destination),
}

/// What became of a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changed {
    /// The note as it is now, or its copy.
    Done(Entry),
    /// Not done: the note is this now.
    Stale(Entry),
    Missing,
}

impl Entry {
    /// Says whether two reads of a note gave the same: it differs after any change of the text, the place or the rest.
    pub fn version(&self) -> String {
        let whole = serde_json::to_string(self).expect("an entry is plain data");
        hash(&whole)[..32].to_owned()
    }

    /// Whether the text, the name or the description has `query`, whatever the case. As the agents' `recall`.
    pub fn matches(&self, query: &str) -> bool {
        crate::tools::matches_query(self, &query.to_lowercase())
    }
}

impl Store {
    /// Changes the note `id`, wherever it is kept, if it is still at `version`. None: whatever its version.
    pub fn change_note(&self, id: Uuid, version: Option<&str>, change: &NoteChange) -> io::Result<Changed> {
        let text = match change {
            NoteChange::Edit(text) => Some(valid_text(text)?),
            NoteChange::Move(_) | NoteChange::Copy(_) => None,
        };
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        let Some(entry) = self.find_anywhere(id)? else {
            return Ok(Changed::Missing);
        };
        if version.is_some_and(|version| version != entry.version()) {
            return Ok(Changed::Stale(entry));
        }
        let mut now = entry.clone();
        match change {
            NoteChange::Edit(_) => now.text = text.unwrap_or_default().to_owned(),
            NoteChange::Move(to) => now.scope = to.scope_for(&now.source),
            NoteChange::Copy(to) => {
                now.scope = to.scope_for(&now.source);
                now.id = Uuid::new_v4();
            }
        }
        if now == entry {
            return Ok(Changed::Done(now));
        }
        // Write the new copy first, so a failure leaves the note where it was.
        self.write_entry(&now)?;
        if matches!(change, NoteChange::Move(_)) && now.scope != entry.scope {
            remove(&self.entry_path(&entry.scope, id))?;
        }
        Ok(Changed::Done(now))
    }

    /// Deletes each note that is still at its version, or none of them: `Err` has the ones that changed, as they are
    /// now. A note that is gone already counts as deleted.
    pub fn forget_notes(&self, notes: &[(Uuid, String)]) -> io::Result<Result<(), Vec<Entry>>> {
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        let mut here = self.read_all_entries()?.entries;
        here.retain(|entry| notes.iter().any(|(id, _)| *id == entry.id));
        let stale = |entry: &&Entry| !notes.contains(&(entry.id, entry.version()));
        let changed: Vec<Entry> = here.iter().filter(stale).cloned().collect();
        if !changed.is_empty() {
            return Ok(Err(changed));
        }
        for entry in here {
            remove(&self.entry_path(&entry.scope, entry.id))?;
        }
        Ok(Ok(()))
    }

    /// Deletes every note of `scopes`, or with None the whole store with the files that do not read, if there are
    /// still `count` notes. `Err` has how many there are now.
    pub fn forget_counted(&self, scopes: Option<&[Scope]>, count: usize) -> io::Result<Result<(), usize>> {
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        let mut here = self.read_all_entries()?.entries;
        here.retain(|entry| scopes.is_none_or(|scopes| scopes.contains(&entry.scope)));
        if here.len() != count {
            return Ok(Err(here.len()));
        }
        if scopes.is_none() {
            self.forget_all_locked()?;
            return Ok(Ok(()));
        }
        for entry in here {
            remove(&self.entry_path(&entry.scope, entry.id))?;
        }
        Ok(Ok(()))
    }

    /// Differs after any change of the notes or of the switch, whoever made it. It opens no note and takes no lock, so
    /// it is cheap enough to ask every second.
    pub fn stamp(&self) -> io::Result<String> {
        let mut folders = vec![self.root.join("personal"), self.root.join("shared")];
        for folder in read_dir_if_present(&self.root.join("repositories"))?
            .into_iter()
            .flatten()
        {
            folders.push(folder?.path());
        }
        let mut files = Vec::new();
        for folder in folders {
            // A folder that goes away meanwhile has no notes.
            for file in read_dir_if_present(&folder).unwrap_or_default().into_iter().flatten() {
                let file = file?;
                if crate::is_note_file(&file).unwrap_or(false)
                    && let Ok(metadata) = file.metadata()
                {
                    files.push(format!("{} {}", file.path().display(), facts(&metadata)));
                }
            }
        }
        files.sort();
        files.push(format!("on {:?}", self.enable_generation()?));
        Ok(hash(&files.join("\n")))
    }
}

/// What tells one state of a file from another. A write puts another file in its place, so the file's number differs
/// even for two writes in one tick of the clock.
fn facts(metadata: &std::fs::Metadata) -> String {
    let changed = metadata
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    #[cfg(unix)]
    let number = std::os::unix::fs::MetadataExt::ino(metadata);
    #[cfg(not(unix))]
    let number = 0;
    format!("{} {number} {}", metadata.len(), changed.unwrap_or_default().as_nanos())
}

#[cfg(test)]
#[path = "checked_tests.rs"]
mod tests;
