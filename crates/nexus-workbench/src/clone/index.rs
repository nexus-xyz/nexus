//! What the host asks about a clone's index around a setup: whether git takes every path in it, and which files with a
//! filter differ from it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{ANSWERS_WITHIN, asked, git_command};
use crate::git;

/// How long git may take to list an index, or to compare or write files. They can be many, and large.
const WITHIN: Duration = Duration::from_secs(120);

/// The tracked files that git reads and writes through a filter (`filter=lfs` in `.gitattributes`).
const FILTERED: [&str; 4] = ["--", ":/", ":(exclude,attr:!filter)", ":(exclude,attr:-filter)"];

/// A new folder that only the host's user may enter, outside every clone. It goes with the value.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Option<Scratch> {
        let folder = std::env::temp_dir().join(format!("nexus-index-{}", uuid::Uuid::new_v4().simple()));
        crate::private_fs::create_dir(&folder)
            .inspect_err(|error| eprintln!("nexus-workbench: could not make {}: {error}", folder.display()))
            .ok()?;
        Some(Scratch(folder))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What git says to `args` in `dest`, whole, with `input`. Names with unusual bytes are quoted, as git reads them too.
/// None when it fails or does not end in time. It asks no remote for a file that is missing here.
fn say(dest: &Path, path: &str, args: &[&str], env: &[(&str, &Path)], input: Option<String>) -> Option<String> {
    let mut command = git_command(path, false, None);
    command
        .args(["-c", "protocol.allow=never", "-c", "core.quotePath=true"])
        .args(["-c", "core.splitIndex=false", "-C"])
        .arg(dest)
        .args(args)
        .envs(env.iter().copied());
    let out = git::output_within_input(command, input.map(String::into_bytes), WITHIN)
        .ok()
        .flatten()?;
    (out.success && out.complete).then_some(out.stdout)
}

/// Whether git itself takes every path in the index of `dest`, and in the one of each worktree of it. git checks each
/// path as it adds the entries to a new index. That one is only compared: the clone keeps its own, with what a sparse
/// checkout notes there.
pub(super) fn has_only_paths_git_takes(dest: &Path, path: &str) -> bool {
    let Ok(git_dir) = std::path::absolute(dest.join(".git")) else {
        return false;
    };
    // Each index is read from its own git folder, which can hold a part of it.
    let mut folders = vec![git_dir.clone()];
    if let Ok(worktrees) = std::fs::read_dir(git_dir.join("worktrees")) {
        folders.extend(worktrees.flatten().map(|entry| entry.path()));
    }
    folders
        .iter()
        .map(|folder| (folder, folder.join("index")))
        // A clone with nothing in it has none.
        .filter(|(_, index)| std::fs::symlink_metadata(index).is_ok())
        .all(|(folder, index)| {
            let same = || {
                let scratch = Scratch::new()?;
                let new = scratch.0.join("index");
                let list = ["ls-files", "--stage"];
                let own = [
                    ("GIT_DIR", folder.as_path()),
                    ("GIT_COMMON_DIR", &git_dir),
                    ("GIT_INDEX_FILE", &index),
                ];
                let entries = say(dest, path, &list, &own, None)?;
                let taken = [("GIT_INDEX_FILE", new.as_path())];
                let add = ["update-index", "--index-info"];
                say(dest, path, &add, &taken, Some(entries.clone()))?;
                Some(say(dest, path, &list, &taken, None)? == entries)
            };
            let same = same().unwrap_or(false);
            if !same {
                eprintln!("nexus-workbench: git does not take every path in {}", index.display());
            }
            same
        })
}

/// The files of `dest` that have a filter and differ from its index, each as git quotes it. None when git does not say.
/// It runs the filters that `dest`'s config names.
fn differing(dest: &Path, path: &str) -> Option<BTreeSet<String>> {
    lines(dest, path, &FILTERED, &[])
}

/// Every file of `dest` that differs from its index, as [`differing`] names them, with or without a filter: the setup
/// can add one. git reads `dest` as if it had a fresh clone's config, so no program that its own config names runs.
pub(super) fn differing_without_filters(dest: &Path, path: &str) -> Option<BTreeSet<String>> {
    let scratch = Scratch::new()?;
    let git_dir = std::path::absolute(dest.join(".git")).ok()?;
    let format = asked(dest, path, &["rev-parse", "--show-object-format"], ANSWERS_WITHIN)?;
    let format = format!("--object-format={}", format.trim());
    say(
        &scratch.0,
        path,
        &["init", "--quiet", "--template=", &format],
        &[],
        None,
    )?;
    lines(
        dest,
        path,
        &[],
        &[
            ("GIT_DIR", &scratch.0.join(".git")),
            ("GIT_WORK_TREE", &std::path::absolute(dest).ok()?),
            ("GIT_INDEX_FILE", &git_dir.join("index")),
            ("GIT_OBJECT_DIRECTORY", &git_dir.join("objects")),
        ],
    )
}

fn lines(dest: &Path, path: &str, files: &[&str], env: &[(&str, &Path)]) -> Option<BTreeSet<String>> {
    let mut args = vec!["ls-files", "--modified"];
    args.extend(files);
    Some(say(dest, path, &args, env, None)?.lines().map(str::to_string).collect())
}

/// What [`put_back_as_stored`] did with the files that have a filter and differ.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Filtered {
    /// Some were put back.
    pub(super) put_back: bool,
    /// Some differed before the setup, so they stay as they are.
    pub(super) left: bool,
}

/// Puts each file of `dest` that has a filter and differs back in the form that git stores, but for those that differed
/// `before` the setup ([`differing_without_filters`]): that may be a person's edit. Without the filter's settings, git
/// shows such a file as changed, and a commit would take its contents as they are. Only for a clone whose config is
/// clean and whose index [`has_only_paths_git_takes`]. None when git did not do it, or what differed before is not known.
pub(super) fn put_back_as_stored(dest: &Path, path: &str, before: Option<&BTreeSet<String>>) -> Option<Filtered> {
    let now = differing(dest, path)?;
    if now.is_empty() {
        return Some(Filtered::default());
    }
    let before = before?;
    let back: Vec<&str> = now.difference(before).map(String::as_str).collect();
    let done = Filtered {
        put_back: !back.is_empty(),
        left: now.iter().any(|file| before.contains(file)),
    };
    if done.put_back {
        let write = ["--literal-pathspecs", "checkout", "--quiet", "--pathspec-from-file=-"];
        say(dest, path, &write, &[], Some(back.join("\n") + "\n"))?;
        // One that still differs would be committed as it is.
        if differing(dest, path)?.difference(before).next().is_some() {
            return None;
        }
    }
    Some(done)
}

#[cfg(all(test, unix))]
#[path = "index_tests.rs"]
mod tests;
