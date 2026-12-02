use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use nexus_agent_memory::{Repository, Scope};
use serde::{Deserialize, Serialize};

use super::filter::Filter;

#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct Selection {
    pub filter: Filter,
    added: BTreeMap<String, BTreeSet<PathBuf>>,
    active: BTreeMap<String, PathBuf>,
}

#[derive(Deserialize)]
struct SavedFolder {
    filter: Filter,
    folders: BTreeMap<String, PathBuf>,
}

impl Selection {
    pub fn read(file: &Path) -> Self {
        let Ok(bytes) = std::fs::read(file) else {
            return Self::default();
        };
        if let Ok(saved) = serde_json::from_slice(&bytes) {
            return saved;
        }
        if let Ok(SavedFolder { filter, folders }) = serde_json::from_slice(&bytes) {
            return Self {
                filter,
                added: folders
                    .iter()
                    .map(|(key, path)| (key.clone(), BTreeSet::from([path.clone()])))
                    .collect(),
                active: folders,
            };
        }
        let mut selection = Self::default();
        if let Ok(folder) = serde_json::from_slice::<PathBuf>(&bytes) {
            let _ = selection.choose_folder(&folder);
        }
        selection
    }

    pub fn write(&mut self, file: &Path) -> io::Result<()> {
        let present = |path: &Path| !matches!(path.try_exists(), Ok(false));
        self.added.retain(|_, folders| {
            folders.retain(|folder| present(folder));
            !folders.is_empty()
        });
        self.active.retain(|_, folder| present(folder));
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        nexus_desktop_core::atomic_file::write_atomic_private(file, &serde_json::to_vec(self)?)
    }

    pub fn choose_folder(&mut self, folder: &Path) -> io::Result<()> {
        let (key, checkout) = self.select_checkout(folder)?;
        self.added.entry(key).or_default().insert(checkout);
        Ok(())
    }

    pub fn pick_checkout(&mut self, folder: &Path) -> io::Result<()> {
        self.select_checkout(folder).map(|_| ())
    }

    fn select_checkout(&mut self, folder: &Path) -> io::Result<(String, PathBuf)> {
        let (key, checkout) =
            identify(folder).ok_or_else(|| io::Error::other("Choose a folder in a Git repository."))?;
        if let Filter::Repository(current) = &self.filter
            && current != &key
        {
            return Err(io::Error::other("Choose a checkout of the selected repository."));
        }
        self.filter = Filter::Repository(key.clone());
        self.active.insert(key.clone(), checkout.clone());
        Ok((key, checkout))
    }

    pub fn known(&self, project_folders: Vec<PathBuf>) -> Checkouts {
        let mut checkouts = Checkouts::default();
        for folder in project_folders {
            checkouts.add_worktrees(&folder);
        }
        for (key, folders) in &self.added {
            for folder in folders {
                if identify(folder).is_some_and(|(found, _)| found == *key) {
                    checkouts.add_worktrees(folder);
                }
            }
        }
        if let Filter::Repository(key) = &self.filter
            && let Some(folder) = key.strip_prefix("git:").and_then(|git| Path::new(git).parent())
        {
            checkouts.add_worktrees(folder);
        }
        checkouts
    }

    fn picked(&self, checkouts: &Checkouts) -> Option<&Path> {
        let Filter::Repository(key) = &self.filter else {
            return None;
        };
        self.active
            .get(key)
            .filter(|path| checkouts.0.get(key).is_some_and(|known| known.contains(*path)))
            .map(PathBuf::as_path)
    }
}

#[derive(Default)]
pub(super) struct Checkouts(BTreeMap<String, BTreeSet<PathBuf>>);

impl Checkouts {
    fn add_worktrees(&mut self, folder: &Path) {
        let Some((key, checkout)) = identify(folder) else {
            return;
        };
        let known = self.0.entry(key).or_default();
        if known.contains(&checkout) {
            return;
        }
        known.extend(
            Repository::worktrees(&checkout)
                .into_iter()
                .filter(|path| path.is_dir()),
        );
        known.insert(checkout);
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    pub fn for_repo(&self, key: &str) -> BTreeSet<PathBuf> {
        self.0.get(key).cloned().unwrap_or_default()
    }

    pub fn exchange_checkout<'a>(&'a self, selection: &'a Selection) -> Option<&'a Path> {
        let Filter::Repository(key) = &selection.filter else {
            return None;
        };
        let paths = self.0.get(key)?;
        if paths.len() == 1 {
            return paths.first().map(PathBuf::as_path);
        }
        selection.picked(self)
    }
}

fn identify(folder: &Path) -> Option<(String, PathBuf)> {
    let checkout = Repository::checkout(folder)?;
    let Scope::Repository(key) = Repository::discover(&checkout)?.scope() else {
        return None;
    };
    Some((key, checkout))
}

pub(super) fn local_project_folders() -> Vec<PathBuf> {
    #[cfg(not(test))]
    if let Ok(Some(store)) = crate::local_store::open()
        && let Ok(projects) = store.projects()
    {
        return projects
            .into_iter()
            .map(|project| PathBuf::from(project.path))
            .collect();
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiple_checkouts_require_a_choice_and_the_choice_survives_reopening() {
        let temp = tempfile::tempdir().unwrap();
        let folders: Vec<_> = ["first", "second"]
            .map(|name| {
                let path = temp.path().join(name);
                std::fs::create_dir(&path).unwrap();
                for args in [
                    &["init", "-q"][..],
                    &["remote", "add", "origin", "https://github.com/o/repository.git"],
                ] {
                    assert!(
                        std::process::Command::new("git")
                            .args(args)
                            .current_dir(&path)
                            .status()
                            .unwrap()
                            .success()
                    );
                }
                Repository::checkout(&path).unwrap()
            })
            .into();
        let key = "remote:github.com/o/repository";
        let mut selection = Selection {
            filter: Filter::Repository(key.into()),
            ..Selection::default()
        };

        let checkouts = selection.known(folders.clone());
        assert_eq!(checkouts.for_repo(key).len(), 2);
        assert!(checkouts.exchange_checkout(&selection).is_none());

        selection.choose_folder(&folders[0]).unwrap();
        selection.choose_folder(&folders[1]).unwrap();
        selection.pick_checkout(&folders[0]).unwrap();
        let file = temp.path().join("selection.json");
        selection.write(&file).unwrap();
        let mut saved = Selection::read(&file);
        let checkouts = saved.known(Vec::new());
        assert_eq!(checkouts.for_repo(key), BTreeSet::from_iter(folders.iter().cloned()));
        assert_eq!(checkouts.exchange_checkout(&saved), Some(folders[0].as_path()));

        saved.filter = Filter::Personal;
        assert!(checkouts.exchange_checkout(&saved).is_none());
    }

    #[test]
    fn writing_selection_drops_deleted_folders_and_keeps_existing_ones() {
        let temp = tempfile::tempdir().unwrap();
        let existing = temp.path().join("existing");
        let deleted = temp.path().join("deleted");
        std::fs::create_dir(&existing).unwrap();
        std::fs::create_dir(&deleted).unwrap();
        let mut selection = Selection {
            added: BTreeMap::from([
                ("one".into(), BTreeSet::from([existing.clone(), deleted.clone()])),
                ("two".into(), BTreeSet::from([deleted.clone()])),
            ]),
            active: BTreeMap::from([("one".into(), deleted.clone()), ("two".into(), deleted.clone())]),
            ..Selection::default()
        };

        std::fs::remove_dir(&deleted).unwrap();
        let file = temp.path().join("selection.json");
        selection.write(&file).unwrap();

        let saved = Selection::read(&file);
        assert_eq!(
            saved.added,
            BTreeMap::from([("one".into(), BTreeSet::from([existing]))])
        );
        assert!(saved.active.is_empty());
    }

    #[test]
    fn a_saved_folder_from_an_earlier_version_selects_its_repository() {
        let temp = tempfile::tempdir().unwrap();
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(temp.path())
                .status()
                .unwrap()
                .success()
        );
        let file = temp.path().join("selection.json");
        std::fs::write(&file, serde_json::to_vec(temp.path()).unwrap()).unwrap();
        let selection = Selection::read(&file);
        let known = selection.known(Vec::new());
        assert_eq!(
            known.exchange_checkout(&selection),
            Repository::checkout(temp.path()).as_deref()
        );
        assert!(matches!(selection.filter, Filter::Repository(_)));
    }
}
