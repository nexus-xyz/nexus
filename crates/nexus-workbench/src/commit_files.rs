//! A commit of only the files that the person sees, and not of everything that changed in the folder.
//!
//! `git commit --only` does the work: it takes the files as they are on disk, and keeps what is staged of others staged.
//! It cannot take a file that became a folder, so such a commit is made in an index of its own ([`commit_apart`]).

use std::collections::HashSet;
use std::path::Path;

use crate::diff_source::{empty_tree, head};
use crate::git::{self, git, git_untrimmed, git_with};

/// In a host's hello: `wb_commit` and `wb_draft_context` take `files`. A host without it would take every change.
pub const FEATURE: &str = "commit-files";

/// The most of the paths, in bytes, that a command line carries. Windows allows 32,767 characters in all.
const ARGUMENTS: usize = 24_000;
/// How many files a refusal names.
const NAMED: usize = 5;

/// A scratch copy of the index, so that looking changes nothing. Removed on drop.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        let name = format!("nexus-commit-{}", uuid::Uuid::new_v4().simple());
        Scratch(std::env::temp_dir().join(name))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(self.0.with_extension("lock"));
    }
}

/// What changed in `dir` since its last commit, new files included: each path, with the old one of a renamed file.
fn changed(dir: &Path) -> Result<Vec<(String, Option<String>)>, String> {
    let scratch = Scratch::new();
    let index = scratch.0.to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", index.as_str())];
    let last = head(dir).map_or_else(|| empty_tree(dir), Ok)?;
    if !git::index_of(dir).is_some_and(|real| git::seed_index(&real, &scratch.0)) {
        git_with(dir, &["read-tree", &last], &env)?;
    }
    // Git pairs a renamed file only when the index knows the new name. A file that it cannot read is not listed.
    let _ = git_with(dir, &["add", "--intent-to-add", "--ignore-errors", "--", "."], &env);
    // `diff-index` calls a file changed when only its time did, unless the index is looked over first. That fails when
    // there is a real change, which is listed below.
    let _ = git_with(dir, &["update-index", "-q", "--refresh"], &env);
    let args = [
        "diff-index",
        "--name-status",
        "--find-renames",
        "--relative",
        "-z",
        &last,
        "--",
    ];
    let listed = git_with(dir, &args, &env)?;
    let mut fields = listed.split('\0').filter(|field| !field.is_empty());
    let mut changed = Vec::new();
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        changed.push(match status.starts_with('R') {
            true => match fields.next() {
                Some(new) => (new.to_owned(), Some(path.to_owned())),
                None => break,
            },
            false => (path.to_owned(), None),
        });
    }
    Ok(changed)
}

fn names(files: &[&str]) -> String {
    let more = files.len().saturating_sub(NAMED);
    let named = files[..files.len() - more].join(", ");
    match more {
        0 => named,
        more => format!("{named} and {more} more"),
    }
}

fn is_outside(path: &str) -> bool {
    let path = Path::new(path);
    path.has_root()
        || path
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
}

/// Whether one of the paths is a folder of the other: a file that became a folder, or the reverse. Git cannot have both.
fn in_the_way(a: &str, b: &str) -> bool {
    let under = |path: &str, folder: &str| path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
    under(a, b) || under(b, a)
}

/// The paths that a commit of `files` takes: a renamed file brings its old path too. Refuses, by name, a file outside
/// `dir` and one with no change.
pub(crate) fn whole(dir: &Path, files: &[String]) -> Result<Vec<String>, String> {
    if files.is_empty() {
        return Err("Pick at least one file to commit.".into());
    }
    let outside: Vec<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|file| is_outside(file))
        .collect();
    if !outside.is_empty() {
        return Err(format!("Not in this folder: {}.", names(&outside)));
    }
    let changed = changed(dir)?;
    let known: HashSet<&str> = changed
        .iter()
        .flat_map(|(path, from)| [Some(path.as_str()), from.as_deref()])
        .flatten()
        .collect();
    let same: Vec<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|file| !known.contains(file))
        .collect();
    if !same.is_empty() {
        return Err(format!("No change to commit in {}.", names(&same)));
    }
    let asked: HashSet<&str> = files.iter().map(String::as_str).collect();
    let mut paths = Vec::new();
    for (path, from) in &changed {
        let both = [Some(path), from.as_ref()];
        let mut both = both.into_iter().flatten();
        if both.clone().any(|path| asked.contains(path.as_str())) {
            paths.extend(both.cloned());
        } else if both.any(|path| asked.iter().any(|asked| in_the_way(path, asked))) {
            paths.push(path.clone());
        }
    }
    Ok(paths)
}

/// Commits `files` of `dir` as `message`, whole, as the person's own git identity (their hooks run). `files` are paths
/// in `dir`. What is staged of other files stays staged.
pub(crate) fn commit(dir: &Path, message: &str, files: &[String], env: &[(&str, &str)]) -> Result<(), String> {
    let paths = whole(dir, files)?;
    let is_open = |name: &str| git(dir, &["rev-parse", "-q", "--verify", name]).is_ok();
    if is_open("MERGE_HEAD") || is_open("CHERRY_PICK_HEAD") {
        return Err("A merge is not finished here, so git cannot commit only some files. Commit every change.".into());
    }
    if !git::knows_identity(dir, env) {
        return Err(git::NO_IDENTITY.to_string());
    }
    if swaps(dir, &paths)? {
        return commit_apart(dir, message, &paths, env);
    }
    // `git commit` finds a file by the index, which has no new ones.
    let untracked: HashSet<String> = git::untracked_files(dir)?.into_iter().collect();
    let new: Vec<&str> = paths
        .iter()
        .filter(|path| untracked.contains(*path))
        .map(String::as_str)
        .collect();
    each_part(&new, |part| {
        let args = ["--literal-pathspecs", "add", "--intent-to-add", "--"];
        git(dir, &[&args[..], part].concat()).map(drop)
    })?;
    let committed = commit_paths(dir, message, &paths, env);
    if committed.is_err() {
        // As it was: the person did not add them.
        let _ = each_part(&new, |part| {
            let args = ["update-index", "--force-remove", "--"];
            git(dir, &[&args[..], part].concat()).map(drop)
        });
    }
    committed
}

/// Whether `path` is a file, a link or a repository in `dir` now, and not in a folder that became a file or a link.
fn on_disk(dir: &Path, path: &str) -> bool {
    let full = dir.join(path);
    let is_folder = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|found| found.is_dir());
    let folders = Path::new(path).ancestors().skip(1);
    let mut folders = folders.filter(|folder| !folder.as_os_str().is_empty());
    folders.all(|folder| is_folder(&dir.join(folder)))
        && std::fs::symlink_metadata(&full).is_ok_and(|found| !found.is_dir() || full.join(".git").exists())
}

/// Whether a file became a folder in `paths`, or a folder a file.
fn swaps(dir: &Path, paths: &[String]) -> Result<bool, String> {
    let listed = git_untrimmed(dir, &["ls-files", "-z"], &[])?;
    let mut files: HashSet<&str> = listed.split('\0').filter(|path| !path.is_empty()).collect();
    files.extend(paths.iter().map(String::as_str));
    let folders = |path: &str| -> Vec<String> {
        let ends = path.match_indices('/').map(|(at, _)| path[..at].to_owned());
        ends.collect()
    };
    let taken: HashSet<&str> = paths.iter().map(String::as_str).collect();
    let below = |path: &&str| folders(path).iter().any(|folder| taken.contains(folder.as_str()));
    Ok(files.iter().any(below)
        || paths.iter().any(|path| {
            let became_folder = dir.join(path).is_dir() && !on_disk(dir, path);
            became_folder || folders(path).iter().any(|folder| files.contains(folder.as_str()))
        }))
}

/// Puts `paths` in the index that `env` names, as they are on disk.
fn stage(dir: &Path, paths: &[String], env: &[(&str, &str)]) -> Result<(), String> {
    let (there, gone): (Vec<&str>, Vec<&str>) = paths.iter().map(String::as_str).partition(|path| on_disk(dir, path));
    // First, so that a new file finds no old one in its way.
    each_part(&gone, |part| {
        let args = ["update-index", "--force-remove", "--"];
        git_with(dir, &[&args[..], part].concat(), env).map(drop)
    })?;
    each_part(&there, |part| {
        // A tracked file can be an ignored one too.
        let args = ["--literal-pathspecs", "add", "--force", "--"];
        git_with(dir, &[&args[..], part].concat(), env).map(drop)
    })
}

/// Commits `paths` from an index of their own. The person's index changes only once the commit is there.
fn commit_apart(dir: &Path, message: &str, paths: &[String], env: &[(&str, &str)]) -> Result<(), String> {
    let scratch = Scratch::new();
    let index = scratch.0.to_string_lossy().into_owned();
    let apart = [env, &[("GIT_INDEX_FILE", index.as_str())]].concat();
    let last = head(dir).map_or_else(|| empty_tree(dir), Ok)?;
    git_with(dir, &["read-tree", &last], &apart)?;
    stage(dir, paths, &apart)?;
    git_with(dir, &["commit", "--quiet", "-m", message], &apart)?;
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    each_part(&paths, |part| {
        let args = ["--literal-pathspecs", "reset", "--quiet", "--"];
        git(dir, &[&args[..], part].concat()).map(drop)
    })
    .map_err(|error| format!("The commit is made, but git still shows its files as changed: {error}"))
}

/// The commit before a pull request goes out: `files`, none of them when the list is empty, or every change.
pub(crate) fn commit_before_push(
    dir: &Path,
    title: &str,
    files: Option<&[String]>,
    marked: bool,
) -> Result<(), String> {
    match files {
        None => git::commit_all(dir, title, marked).map(drop),
        Some([]) => Ok(()),
        Some(files) => git::commit_some(dir, title, files, marked),
    }
}

fn commit_paths(dir: &Path, message: &str, paths: &[String], env: &[(&str, &str)]) -> Result<(), String> {
    let start = ["--literal-pathspecs", "commit", "--quiet", "--only", "-m", message];
    let bytes: usize = paths.iter().map(|path| path.len() + 1).sum();
    if bytes + message.len() <= ARGUMENTS {
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        return git_with(dir, &[&start[..], &["--"], &paths].concat(), env).map(drop);
    }
    let list = Scratch::new();
    std::fs::write(&list.0, paths.join("\0")).map_err(|error| error.to_string())?;
    let from = format!("--pathspec-from-file={}", list.0.display());
    git_with(
        dir,
        &[&start[..], &[from.as_str(), "--pathspec-file-nul"]].concat(),
        env,
    )
    .map(drop)
}

/// Runs `each` with as many of `paths` as a command line carries, until all are done.
fn each_part(paths: &[&str], mut each: impl FnMut(&[&str]) -> Result<(), String>) -> Result<(), String> {
    let mut rest = paths;
    while !rest.is_empty() {
        let fits = fits(rest).max(1);
        each(&rest[..fits])?;
        rest = &rest[fits..];
    }
    Ok(())
}

/// How many of `paths`, from the first, a command line carries.
fn fits(paths: &[&str]) -> usize {
    let mut bytes = 0;
    let within = |path: &&&str| {
        bytes += path.len() + 1;
        bytes <= ARGUMENTS
    };
    paths.iter().take_while(within).count()
}

/// The change of `files` since the last commit, for a draft of the message: a diff of at most `max` bytes with whether
/// it was cut, and the files that git does not track yet.
pub(crate) fn patch(dir: &Path, files: &[String], max: usize) -> Result<(String, bool, Vec<String>), String> {
    let paths = whole(dir, files)?;
    let mut untracked = git::untracked_files(dir)?;
    untracked.retain(|path| paths.contains(path));
    let Some(last) = head(dir) else {
        return Ok((String::new(), false, untracked));
    };
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    // The diff is cut long before it holds so many files.
    let part = &paths[..fits(&paths).max(1)];
    let args = [
        "--literal-pathspecs",
        "-c",
        git::KEEP_BLANK_CONTEXT,
        "diff-index",
        "--patch",
        "--no-color",
        "--no-ext-diff",
        "--find-renames",
        "--relative",
        &last,
        "--",
    ];
    let mut text = git_untrimmed(dir, &[&args[..], part].concat(), &[])?;
    let cut = git::cut_patch(&mut text, max) || part.len() < paths.len();
    Ok((text, cut, untracked))
}

/// What the branch in `dir` changes since the commit `start` when a commit of `files` is on it: for the words of a pull
/// request that leaves the other changes out. A diff of at most `max` bytes, with whether it was cut.
pub(crate) fn branch_patch(dir: &Path, start: &str, files: &[String], max: usize) -> Result<(String, bool), String> {
    let scratch = Scratch::new();
    let index = scratch.0.to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", index.as_str())];
    git_with(dir, &["read-tree", "HEAD"], &env)?;
    if !files.is_empty() {
        stage(dir, &whole(dir, files)?, &env)?;
    }
    let tree = git_with(dir, &["write-tree"], &env)?;
    let args = [
        "-c",
        git::KEEP_BLANK_CONTEXT,
        "diff-tree",
        "-r",
        "--patch",
        "--no-color",
        "--no-ext-diff",
        "--find-renames",
        "--relative",
        start,
        tree.trim(),
        "--",
    ];
    let mut text = git_untrimmed(dir, &args, &[])?;
    let cut = git::cut_patch(&mut text, max);
    Ok((text, cut))
}

#[cfg(test)]
#[path = "commit_files_tests.rs"]
mod tests;
