//! Puts a folder's files back as they were at a checkpoint, in a way that can still be undone: the going back of the
//! conversation can fail after it (`rewind.rs`). What it replaces or deletes waits in a folder beside the files, moved
//! there and not copied, so nothing is too big for it. What nothing shows as the agent's stays (`made_files.rs`), and
//! when it is where a file must come back, nothing changes.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::git::{self, RevertStep};
use crate::made_files::{Going, PlanBack, in_the_way, is_copy};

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
}

/// What going back did to the files, or would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesBack {
    /// How many files changed.
    pub files: u32,
    /// The files that stay as they are: nothing shows that the agent made them so.
    pub stayed: Vec<String>,
    /// The files that changed after the agent's last turn, and lost that change because an older one came back.
    pub edited: Vec<String>,
}

impl FilesBack {
    /// What `plan` changes, and what to tell the person of it.
    pub(crate) fn read(plan: &PlanBack) -> Result<(Going, Self), String> {
        let mut going = plan.read()?;
        let names = git::refs(&plan.dir, &plan.checkpoints)?;
        let edited = lose_edits(&plan.dir, &names, &going.steps)?;
        let files = u32::try_from(going.steps.len()).unwrap_or(u32::MAX);
        let stayed = std::mem::take(&mut going.stayed);
        Ok((going, FilesBack { files, stayed, edited }))
    }
}

/// The files in `steps` that changed after the agent's last turn, and lose that change when the older ones come back.
/// Nothing shows who changed them. `names`: the session's checkpoints, sorted.
fn lose_edits(dir: &Path, names: &[String], steps: &[RevertStep]) -> Result<Vec<String>, String> {
    let there = |step: &&RevertStep| step.kept && !step.repository && !step.is_missing();
    let steps: Vec<&RevertStep> = steps.iter().filter(there).collect();
    let Some(last) = names.iter().rfind(|name| !is_copy(name)) else {
        return Ok(vec![]);
    };
    let paths: Vec<&str> = steps.iter().map(|step| step.path.as_str()).collect();
    let as_left = git::entries(dir, last, &paths)?;
    let edited = steps.iter().filter(|step| as_left.get(&step.path) != Some(&step.now));
    Ok(edited.map(|step| step.path.clone()).collect())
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
pub(crate) fn swap(dir: &Path, target: &str, steps: &[RevertStep]) -> Result<Swapped, NotBack> {
    let mut swapped = Swapped {
        dir: dir.to_path_buf(),
        aside: dir.join(format!(".nexus-going-back-{}", uuid::Uuid::new_v4().simple())),
        moved: vec![],
        written: vec![],
        made: BTreeSet::new(),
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
    fn run(&mut self, steps: &[RevertStep], target: &str) -> Result<(), String> {
        let said = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
        std::fs::create_dir(&self.aside).map_err(|error| said(&self.aside, error))?;
        let ignore = self.aside.join(".gitignore");
        std::fs::write(&ignore, "*\n").map_err(|error| said(&ignore, error))?;
        // What goes comes first. A link that goes then never leads a later path out of the folder.
        for step in steps.iter().filter(|step| !step.kept) {
            self.take(Path::new(&step.path))?;
        }
        let kept: Vec<RevertStep> = steps.iter().filter(|step| step.kept).cloned().collect();
        // The plan looked too, but a file can come there since. What had to go is gone, so what is still there stays.
        if let Some((blocks, path)) = in_the_way(&self.dir, &kept) {
            return Err(format!("{} is where {path} must come back.", blocks.display()));
        }
        // git leaves a repository inside the folder alone, so it stays in its place.
        for step in kept.iter().filter(|step| !step.repository) {
            self.take(Path::new(&step.path))?;
        }
        for step in kept.iter().filter(|step| !step.repository) {
            let path = Path::new(&step.path);
            self.written.push(path.to_path_buf());
            let above = path.ancestors().skip(1);
            let missing = above.filter(|folder| !self.dir.join(folder).exists());
            self.made.extend(missing.map(Path::to_path_buf));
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
