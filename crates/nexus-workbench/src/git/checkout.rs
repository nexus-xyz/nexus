//! Guard a checkout while checking a preview and writing its result.
//! Use Git's index lock as a private index. Only publish it after the operation succeeds.
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use super::{git, git_with, index_of};
use crate::Result;

pub(crate) struct Index {
    path: PathBuf,
    lock: PathBuf,
}

impl Drop for Index {
    fn drop(&mut self) {
        if !self.lock.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.lock);
        }
    }
}

impl Index {
    pub(crate) fn acquire(dir: &Path) -> Result<Self> {
        Self::copy(dir, "lock")
    }

    fn copy(dir: &Path, extension: &str) -> Result<Self> {
        let path = index_of(dir).ok_or("Cannot locate the Git index.")?;
        let lock = path.with_extension(extension);
        fs::File::create_new(&lock).map_err(|e| format!("Cannot lock the Git index: {e}"))?;
        let guard = Self { path, lock };
        copy_index(&guard.path, &guard.lock)?;
        Ok(guard)
    }

    pub(crate) fn env(&self) -> Result<(&'static str, &str)> {
        Ok(("GIT_INDEX_FILE", self.lock.to_str().ok_or("Invalid Git index path.")?))
    }

    pub(crate) fn publish(mut self) -> Result<()> {
        fs::rename(&self.lock, &self.path).map_err(|e| format!("Cannot install the updated Git index: {e}"))?;
        self.lock.clear();
        Ok(())
    }
}

fn copy_index(path: &Path, target: &Path) -> Result<()> {
    if !super::seed_index(path, target) {
        return Err("Cannot copy the Git index safely.".into());
    }
    Ok(())
}

/// The first tree identifies staging. The second identifies exactly what Commit & keep would commit.
fn reviewed_trees(dir: &Path, index: &Index) -> Result<String> {
    let env = [index.env()?];
    let staged = git_with(dir, &["write-tree"], &env)?;
    git_with(dir, &["add", "--all"], &env)?;
    let proposed = git_with(dir, &["write-tree"], &env)?;
    Ok(format!("{staged}:{proposed}"))
}

pub(crate) fn snapshot(dir: &Path) -> Result<String> {
    let index = Index::copy(dir, &format!("review-{}", uuid::Uuid::new_v4()))?;
    reviewed_trees(dir, &index)
}

pub(crate) fn commit_reviewed(
    dir: &Path,
    branch: &str,
    head: &str,
    expected: &str,
    message: &str,
    marked: bool,
) -> Result<String> {
    use crate::linked::merge::STALE_CHILD_HEAD;
    use nexus_client::commit_trailer::{Surface, VARIABLE, parameters};
    let index = Index::acquire(dir)?;
    if super::checked_out(dir).as_deref() != Some(branch)
        || super::head_commit(dir).as_deref() != Some(head)
        || reviewed_trees(dir, &index)? != expected
    {
        return Err(STALE_CHILD_HEAD.into());
    }
    let trailer = marked.then(|| parameters(std::env::var(VARIABLE).ok().as_deref(), Surface::Desktop));
    let mut env = vec![index.env()?];
    if let Some(value) = &trailer {
        env.push((VARIABLE, value));
    }
    git_with(dir, &["commit", "--quiet", "-m", message], &env)?;
    index.publish()?;
    let tip = git(dir, &["rev-parse", "HEAD"])?;
    if git(dir, &["rev-parse", &format!("{tip}^1")])? != head
        || !expected.ends_with(&format!(":{}", git(dir, &["rev-parse", &format!("{tip}^{{tree}}")])?))
    {
        return Err(STALE_CHILD_HEAD.into());
    }
    Ok(tip)
}

/// Git overwrites ignored files even during a two-tree checkout. Include them in the collision check.
/// Work with components so a file can also collide with a directory above or below it.
pub(crate) fn check_incoming(dir: &Path, old: &str, new: &str) -> Result<()> {
    let listing = |args: &[&str]| {
        let mut command = super::git_command(dir);
        command.args(args);
        let out = super::output_within_input(command, None, std::time::Duration::from_secs(20))
            .map_err(|e| e.to_string())?
            .ok_or("Checking incoming paths timed out.")?;
        if !out.complete || !out.success {
            return Err("Cannot safely check incoming Git paths.".to_string());
        }
        Ok(out.stdout)
    };
    let incoming = listing(&[
        "diff-tree",
        "-r",
        "--no-commit-id",
        "--name-only",
        "--no-renames",
        "--diff-filter=ACMRT",
        "-z",
        old,
        new,
        "--",
    ])?;
    let paths: BTreeSet<&Path> = incoming.split_terminator('\0').map(Path::new).collect();
    if paths.is_empty() {
        return Ok(());
    }
    let files = listing(&["ls-files", "--others", "-z", "--"])?;
    for file in files.split_terminator('\0').map(Path::new) {
        if file.ancestors().any(|p| paths.contains(p))
            || paths.range(file..).next().is_some_and(|p| p.starts_with(file))
        {
            return Err(format!(
                "git refused the merge: untracked file {} would be overwritten.",
                file.display()
            ));
        }
    }
    Ok(())
}

/// Prepare a conditional update of the recorded branch. Git holds the ref locks through checkout.
/// Closing stdin without commit aborts the transaction.
pub(crate) fn undo(
    dir: &Path,
    branch: &str,
    old: &str,
    new: &str,
    before_write: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let index = Index::acquire(dir)?;
    let env = [index.env()?];
    let reference = format!("refs/heads/{branch}");
    let mut child = super::git_command(dir)
        .args(["update-ref", "--stdin", "-m", "Undo subsession keep"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut checked_out = false;
    let result: Result<()> = (|| {
        let mut input = child.stdin.take().ok_or("Missing Git input.")?;
        let mut output = BufReader::new(child.stdout.take().ok_or("Missing Git output.")?);
        writeln!(input, "start\nupdate {reference} {new} {old}\nprepare").map_err(|e| e.to_string())?;
        for expected in ["start: ok", "prepare: ok"] {
            let mut line = String::new();
            output.read_line(&mut line).map_err(|e| e.to_string())?;
            if line.trim() != expected {
                return Err("The branch moved or could not be locked. Refresh before undoing.".into());
            }
        }
        if git(dir, &["symbolic-ref", "HEAD"])? != reference || super::tracked_changed_count(dir)? != 0 {
            return Err("The branch or index changed. Refresh before undoing.".into());
        }
        check_incoming(dir, old, new)?;
        git_with(dir, &["update-index", "--refresh"], &env)?;
        before_write()?;
        git_with(dir, &["read-tree", "-m", "-u", old, new], &env)?;
        checked_out = true;
        writeln!(input, "commit").map_err(|e| e.to_string())?;
        drop(input);
        let mut line = String::new();
        output.read_line(&mut line).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let status = child.wait().map_err(|e| e.to_string())?;
    if !checked_out {
        return result;
    }
    if !status.success() || result.is_err() {
        git_with(dir, &["read-tree", "-m", "-u", new, old], &env)?;
        return Err("Git refused the conditional branch update.".into());
    }
    index.publish()
}
