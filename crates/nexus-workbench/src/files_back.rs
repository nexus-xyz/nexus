//! Puts a folder's files back as they were at a checkpoint, in a way that can still be undone: the going back of the
//! conversation can fail after it (`rewind.rs`). What it replaces or deletes waits in a folder beside the files, moved
//! there and not copied, so nothing is too big for it. What nothing shows as the agent's stays (`made_files.rs`), and
//! when it is where a file must come back, nothing changes.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::git;

/// The files are back, and what they replaced still exists. End it with [`Swapped::keep`] or [`Swapped::undo`].
#[derive(Debug)]
pub(crate) struct Swapped {
    dir: PathBuf,
    /// Where what was there waits. git ignores it, so no checkpoint takes it, also when Nexus dies here.
    aside: PathBuf,
    /// Each thing that moved there: its path in `dir` and its name in `aside`, in the order they went.
    moved: Vec<(PathBuf, PathBuf)>,
    /// What git wrote, or was about to write.
    written: Vec<PathBuf>,
    /// The folders that git made for it.
    made: BTreeSet<PathBuf>,
    /// How many files changed.
    pub(crate) files: u32,
}

/// Why the files are not back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotBack {
    pub reason: String,
    /// The paths that could not be put as they were before, so the folder changed. Empty: nothing changed.
    pub left: Vec<String>,
}

impl From<String> for NotBack {
    fn from(reason: String) -> Self {
        NotBack { reason, left: vec![] }
    }
}

impl From<&str> for NotBack {
    fn from(reason: &str) -> Self {
        reason.to_owned().into()
    }
}

/// Takes `steps` towards the checkpoint `target` in `dir`. When one fails, every file is as it was, or the error says
/// which are not.
pub(crate) fn swap(dir: &Path, target: &str, steps: &[git::RevertStep]) -> Result<Swapped, NotBack> {
    let mut swapped = Swapped {
        dir: dir.to_path_buf(),
        aside: dir.join(format!(".nexus-going-back-{}", uuid::Uuid::new_v4().simple())),
        moved: vec![],
        written: vec![],
        made: BTreeSet::new(),
        files: u32::try_from(steps.len()).unwrap_or(u32::MAX),
    };
    if steps.is_empty() {
        return Ok(swapped);
    }
    match swapped.run(steps, target) {
        Ok(()) => Ok(swapped),
        Err(reason) => Err(swapped.undo(reason)),
    }
}

impl Swapped {
    fn run(&mut self, steps: &[git::RevertStep], target: &str) -> Result<(), String> {
        let said = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
        std::fs::create_dir(&self.aside).map_err(|error| said(&self.aside, error))?;
        let ignore = self.aside.join(".gitignore");
        std::fs::write(&ignore, "*\n").map_err(|error| said(&ignore, error))?;
        // What goes comes first. A link that goes then never leads a later path out of the folder.
        for step in steps.iter().filter(|step| !step.kept) {
            self.take(Path::new(&step.path))?;
        }
        let kept: Vec<&git::RevertStep> = steps.iter().filter(|step| step.kept).collect();
        for step in &kept {
            let path = Path::new(&step.path);
            // git leaves a repository inside the folder alone, so it stays in its place.
            if step.repository {
                continue;
            }
            // What had to go is gone, so what is still where this file or one of its folders belongs stays.
            let blocks = above(path)
                .find(|above| {
                    let there = std::fs::symlink_metadata(self.dir.join(above));
                    there.is_ok_and(|there| !there.is_dir())
                })
                .or_else(|| a_file_in(&self.dir, path));
            if let Some(blocks) = blocks {
                return Err(format!(
                    "{} is where {} must come back, and nothing shows that the agent made it. Move it, then go back again.",
                    blocks.display(),
                    path.display()
                ));
            }
            self.take(path)?;
        }
        for step in kept.iter().filter(|step| !step.repository) {
            let path = Path::new(&step.path);
            self.written.push(path.to_path_buf());
            let missing = above(path).filter(|above| !self.dir.join(above).exists());
            self.made.extend(missing);
        }
        git::restore_from(&self.dir, target, kept.iter().map(|step| step.path.as_str()))
    }

    /// Moves what is at `path` aside, when something is there.
    fn take(&mut self, path: &Path) -> Result<(), String> {
        let from = self.dir.join(path);
        match std::fs::symlink_metadata(&from) {
            Ok(_) => {}
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => return Ok(()),
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
        let name = PathBuf::from(self.moved.len().to_string());
        std::fs::rename(&from, self.aside.join(&name)).map_err(|error| format!("{}: {error}", path.display()))?;
        self.moved.push((path.to_path_buf(), name));
        Ok(())
    }

    /// The conversation went back too: what the files replaced goes.
    pub(crate) fn keep(self) {
        if let Err(error) = remove_if_there(&self.aside) {
            eprintln!("nexus-workbench: {}: {error}", self.aside.display());
        }
    }

    /// Puts every file as it was before, for `reason`. The answer says so, or which could not be put back.
    pub(crate) fn undo(self, reason: String) -> NotBack {
        let reason = format!("{}.", reason.trim_end().trim_end_matches('.'));
        let mut left = Vec::new();
        for path in &self.written {
            if let Err(error) = remove_if_there(&self.dir.join(path)) {
                left.push(format!("{} ({error})", path.display()));
            }
        }
        // The deepest first. One that something else wrote in stays: when a file belongs there, the next step says so.
        for folder in self.made.iter().rev() {
            std::fs::remove_dir(self.dir.join(folder)).ok();
        }
        for (path, name) in self.moved.iter().rev() {
            let to = self.dir.join(path);
            // `rename` would replace a file that came there since.
            let back = match std::fs::symlink_metadata(&to) {
                Ok(_) => Err("another file is there now".to_owned()),
                Err(_) => std::fs::rename(self.aside.join(name), &to).map_err(|error| error.to_string()),
            };
            if let Err(error) = back {
                let held = self.aside.join(name);
                left.push(format!("{} ({error}): it is at {}", path.display(), held.display()));
            }
        }
        if left.is_empty() {
            self.keep();
            let reason = format!("{reason} Nothing changed: the files and the conversation are as they were.");
            return NotBack { reason, left };
        }
        let reason = format!(
            "{reason} The conversation did not change, but these files could not be put as they were: {}.",
            left.join(", ")
        );
        NotBack { reason, left }
    }
}

/// The folders over `path`, the outer one first.
fn above(path: &Path) -> impl Iterator<Item = PathBuf> {
    let mut folders: Vec<PathBuf> = path
        .ancestors()
        .skip(1)
        .filter(|folder| !folder.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .collect();
    folders.reverse();
    folders.into_iter()
}

/// Something in the folder at `path` that is no folder itself. None: `path` is no folder, or it holds nothing.
fn a_file_in(dir: &Path, path: &Path) -> Option<PathBuf> {
    let mut folders = vec![path.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let there = std::fs::symlink_metadata(dir.join(&folder));
        if !there.is_ok_and(|there| there.is_dir()) {
            continue;
        }
        // One that cannot be read may hold something.
        let Ok(entries) = std::fs::read_dir(dir.join(&folder)) else {
            return Some(folder);
        };
        for entry in entries {
            let Ok(entry) = entry else { return Some(folder) };
            let inside = folder.join(entry.file_name());
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(inside),
                _ => return Some(inside),
            }
        }
    }
    None
}

fn remove_if_there(path: &Path) -> std::io::Result<()> {
    let removed = match std::fs::symlink_metadata(path) {
        Ok(there) if there.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(error) => Err(error),
    };
    match removed {
        Err(error) if !matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "files_back_tests.rs"]
mod tests;
