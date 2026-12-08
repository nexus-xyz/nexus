//! Whether a project's agents share notes across projects, and moving notes between scopes.
//!
//! A project shares by default: an agent's `remember` saves for all projects ([`Scope::Shared`]), and its sessions
//! read shared, personal and this repository's notes. A project set to "This repository only" saves to its repository
//! and does not read other projects' shared notes. Desktop keeps the choice per project; the CLI keeps it per
//! repository in the memory root ([`Store::sharing`]). Notes never move when the choice changes.

use std::collections::BTreeMap;
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{Entry, Repository, Scope, Source, Store, remove, write_atomic};

/// The CLI's per-repository choices, keyed by repository. A repository that is not listed shares.
const SHARING_FILE: &str = "sharing.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sharing {
    /// Agents save notes for all projects and read every project's shared notes.
    #[default]
    Shared,
    /// Agents save to this repository and read only its notes and the person's own.
    Repository,
    /// Agents do not use shared memory.
    Off,
}

impl Sharing {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "shared" => Some(Self::Shared),
            "repository" => Some(Self::Repository),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Repository => "repository",
            Self::Off => "off",
        }
    }

    /// An unknown launch value keeps notes in the repository.
    pub fn from_env_value(value: &str) -> Self {
        Self::parse(value).unwrap_or(Self::Repository)
    }

    /// Whether a session in this mode reads notes of `scope` (its own repository is checked by the caller).
    pub(crate) fn reads_shared(self) -> bool {
        self == Self::Shared
    }
}

/// Where Move to… and Copy to… send a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    /// All projects: the person's own and imported notes stay personal, an agent's note becomes shared.
    AllProjects,
    /// One repository, by its key.
    Repository(String),
}

impl Destination {
    fn scope_for(&self, source: &Source) -> Scope {
        match self {
            Self::AllProjects if matches!(source, Source::Session { .. }) => Scope::Shared,
            Self::AllProjects => Scope::Personal,
            Self::Repository(key) => Scope::Repository(key.clone()),
        }
    }
}

impl Store {
    /// The CLI's choice for `repository`. Use Shared if it has no stored choice.
    pub fn sharing(&self, repository: Option<&Repository>) -> io::Result<Sharing> {
        let Some(repository) = repository else {
            return Ok(Sharing::Shared);
        };
        let choices = self.sharing_choices()?;
        Ok(choices.get(repository.key()).map_or(Sharing::Shared, |value| {
            value.as_str().map_or(Sharing::Repository, Sharing::from_env_value)
        }))
    }

    /// [`Store::sharing`] for a launch: when the choices do not read, keep the session to its repository rather than
    /// share what the person may have kept apart.
    pub fn sharing_or_repository(&self, repository: Option<&Repository>) -> Sharing {
        self.sharing(repository).unwrap_or_else(|error| {
            eprintln!("Could not read the shared memory choices, so notes stay in this repository: {error}");
            Sharing::Repository
        })
    }

    /// Keep the CLI's choice for `repository`.
    pub fn set_sharing(&self, repository: &Repository, sharing: Sharing) -> io::Result<()> {
        let _lock = self.lock()?;
        let mut choices = self.sharing_choices()?;
        match sharing {
            Sharing::Shared => choices.remove(repository.key()),
            Sharing::Repository | Sharing::Off => {
                choices.insert(repository.key().to_string(), Value::from(sharing.as_str()))
            }
        };
        let path = self.root.join(SHARING_FILE);
        if choices.is_empty() {
            return remove(&path).map(drop);
        }
        write_atomic(&path, &serde_json::to_vec_pretty(&choices)?)
    }

    fn sharing_choices(&self) -> io::Result<BTreeMap<String, Value>> {
        match std::fs::read(self.root.join(SHARING_FILE)) {
            // A file that does not parse is an error, not "no choice": reading it as empty would share every
            // repository the person kept apart, and the next save would overwrite their other choices.
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "The shared memory choices in {} do not read. Fix or delete the file, then set them again.",
                        self.root.join(SHARING_FILE).display()
                    ),
                )
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(error),
        }
    }

    /// Where a note is kept, whatever the reader may see. None: no such note.
    pub fn locate(&self, id: Uuid) -> io::Result<Option<Scope>> {
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        Ok(self.find_anywhere(id)?.map(|entry| entry.scope))
    }

    /// Move a note, keeping its ID, date and source. None: no such note.
    pub fn move_to(&self, id: Uuid, destination: &Destination) -> io::Result<Option<Entry>> {
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        let Some(mut entry) = self.find_anywhere(id)? else {
            return Ok(None);
        };
        let from = entry.scope.clone();
        entry.scope = destination.scope_for(&entry.source);
        if entry.scope != from {
            // Write the new copy first, so a failure leaves the note where it was.
            self.write_entry(&entry)?;
            remove(&self.entry_dir(&from).join(format!("{id}.md")))?;
        }
        Ok(Some(entry))
    }

    /// Copy a note under a new ID, keeping its text, name, description, date and source. None: no such note.
    pub fn copy_to(&self, id: Uuid, destination: &Destination) -> io::Result<Option<Entry>> {
        self.require_enabled()?;
        let _lock = self.lock()?;
        self.require_enabled()?;
        let Some(mut entry) = self.find_anywhere(id)? else {
            return Ok(None);
        };
        entry.scope = destination.scope_for(&entry.source);
        entry.id = Uuid::new_v4();
        self.write_entry(&entry)?;
        Ok(Some(entry))
    }
}

#[cfg(test)]
#[path = "sharing_tests.rs"]
mod tests;
