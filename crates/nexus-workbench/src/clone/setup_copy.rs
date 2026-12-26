//! A cloud machine's setup script runs in its own copy of each repository, never in the clone the agent works in.
//!
//! The copies are under `~/.nexus` ([`COPIES`]), which only the host's user may enter. The run sees each copy at its
//! clone's own path, through a mount only it has ([`crate::setup_user::Mount`]). So what the script makes holds the
//! right paths (a Python environment's, for one), while the clone stays the host's.
//!
//! When the script ended well and none of its processes is left, [`Copies::deliver`] moves what it made into the clones:
//! - what git ignores (`node_modules`, `.venv`): each whole;
//! - other new files, one by one, and new empty folders.
//!
//! Each only where the clone has nothing: what is in a clone is never replaced. Nothing named `.git` is moved, at any
//! depth. Every path is followed below its own folder, never through a link ([`beneath`]): the script chose what is in
//! the copy.
//!
//! Its edits to files git tracks are not applied: the agent may have the same file open. They are kept as a patch
//! ([`PATCHES`]) and told ([`Changes`]), and so is all else that the clones did not get.
//!
//! git lists what is new with the clone's own config and an index taken before the run, so nothing the script wrote
//! into its copy's `.git` is ever used. Each git run has a limit ([`GIT_LIMIT`]).
//!
//! A script that fails delivers nothing. The next run then starts from the clone as it was; the package caches in the
//! setup user's home keep it fast.

mod beneath;

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::io::Error;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use beneath::{Moved, Root};

use super::git_command;
use crate::cloud_setup::Changes;
use crate::process;
use crate::project_env::Secrets;

/// Under the home folder: the copies of the run that goes on, in a folder of its own.
const COPIES: &str = ".nexus/setup-copies";

/// Under the home folder: one patch per repository whose tracked files the last setup changed.
const PATCHES: &str = ".nexus/setup-changes";

/// The longest one git run over a copy may take, in seconds.
const GIT_LIMIT: &str = "120";

/// The largest file that is compared, or kept as a patch.
const COMPARED: u64 = 8 * 1024 * 1024;

/// What a disk must have free beside the copies, for what the script installs.
const LEFT_FREE: u64 = 5 * 1024 * 1024 * 1024;

/// How a git LFS pointer starts, and the most it holds.
const LFS_POINTER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n";
const LFS_POINTER_MOST: u64 = 1024;

/// One repository of the run.
#[derive(Debug)]
pub(super) struct RepoCopy {
    /// The clone the agent works in.
    pub(super) clone: PathBuf,
    /// The run's own copy of it.
    pub(super) copy: PathBuf,
    /// The clone's index as it was before the run.
    index: PathBuf,
    /// The clone's settings and refs as they were before the run.
    git: GitState,
}

/// The copies of one run. Dropping it removes them.
#[derive(Debug)]
pub(super) struct Copies {
    root: PathBuf,
    home: PathBuf,
    pub(super) repos: Vec<RepoCopy>,
}

impl Copies {
    /// Copies each of `repos` for run `run_id`. An error leaves nothing: the caller runs the setup in the clones.
    pub(super) fn make(home: &Path, run_id: &str, repos: &[&Path]) -> std::io::Result<Copies> {
        let root = home.join(COPIES).join(run_id);
        crate::private_fs::create_dir_all(&root)?;
        let mut copies = Copies {
            root,
            home: home.to_path_buf(),
            repos: Vec::new(),
        };
        let disk = std::fs::metadata(&copies.root)?.dev();
        let free = rustix::fs::statvfs(&copies.root)?;
        if !fits(size_of(repos)?, free.f_bavail * free.f_frsize) {
            return Err(Error::other("the disk has no room for a copy"));
        }
        for (at, repo) in repos.iter().enumerate() {
            // The clone's parts are moved in by name at the end, which needs one disk.
            if std::fs::symlink_metadata(repo)?.dev() != disk {
                return Err(Error::other(format!("{} is on another disk", repo.display())));
            }
            let mut made = RepoCopy {
                clone: repo.to_path_buf(),
                copy: copies.root.join(at.to_string()),
                index: copies.root.join(format!("{at}.index")),
                git: GitState::default(),
            };
            // `--reflink`: a disk that can share the blocks copies no data.
            let out = process::command("cp")
                .args(["-a", "--reflink=auto", "-T", "--"])
                .arg(repo)
                .arg(&made.copy)
                .stdin(Stdio::null())
                .output()?;
            if !out.status.success() {
                let why = String::from_utf8_lossy(&out.stderr);
                let why = why.lines().next().unwrap_or("cp failed").to_string();
                return Err(Error::other(why));
            }
            std::fs::copy(repo.join(".git/index"), &made.index)?;
            made.git = GitState::read(&Root::open(&made.copy)?);
            copies.repos.push(made);
        }
        Ok(copies)
    }

    /// Moves what the script made into the clones, and answers what it left out. Call it once none of the script's
    /// processes is left and the copies are the host's again. `path` is git's `PATH`; the difference that is told holds
    /// none of `secrets`.
    pub(super) fn deliver(&self, path: &str, secrets: &Secrets) -> Changes {
        let mut changes = Changes::default();
        let patches = self.home.join(PATCHES);
        let _ = std::fs::remove_dir_all(&patches);
        for repo in &self.repos {
            let name = repo
                .clone
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Err(error) = repo.deliver(path, &name, &patches, &mut changes) {
                eprintln!("nexus-workbench: setup in {}: {error}", repo.clone.display());
                changes
                    .left
                    .push(format!("{name}: what it made could not be moved ({error})"));
            }
        }
        // Before they are cut: a value cut in two would not be found.
        changes.diff = secrets.redact(&changes.diff);
        for line in changes.files.iter_mut().chain(&mut changes.left) {
            *line = secrets.redact(line);
        }
        changes.make_plain();
        changes
    }
}

impl Drop for Copies {
    fn drop(&mut self) {
        remove(&self.root);
    }
}

/// Removes the copies a run that was cut off left. Call it once none of its processes is left.
pub(super) fn clear_left(home: &Path) {
    let Ok(entries) = std::fs::read_dir(home.join(COPIES)) else {
        return;
    };
    for entry in entries.flatten() {
        remove(&entry.path());
    }
}

/// Removes `root`. A run that was cut off leaves files of the setup's user, and a package cache has folders nobody may
/// write in: what the host's user cannot remove, root does.
fn remove(root: &Path) {
    if std::fs::remove_dir_all(root).is_ok() || std::fs::symlink_metadata(root).is_err() {
        return;
    }
    if let Err(error) = crate::setup_user::remove(root) {
        eprintln!("nexus-workbench: could not remove {}: {error}", root.display());
    }
}

/// What the script may change in a git folder that no clone gets: each file's digest.
#[derive(Debug, Default, PartialEq, Eq)]
struct GitState {
    /// Config and hooks.
    settings: BTreeMap<PathBuf, Option<Vec<u8>>>,
    /// The checked-out commit, branches and tags.
    refs: BTreeMap<PathBuf, Option<Vec<u8>>>,
}

impl GitState {
    /// The most of one file that counts, and the most files.
    const MOST: u64 = 64 * 1024 * 1024;
    const FILES: usize = 20_000;

    fn read(repo: &Root) -> GitState {
        GitState {
            settings: GitState::below(repo, &["config", "config.worktree", "hooks"]),
            refs: GitState::below(repo, &["HEAD", "packed-refs", "refs"]),
        }
    }

    fn below(repo: &Root, names: &[&str]) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut found = BTreeMap::new();
        let mut next: Vec<PathBuf> = names.iter().map(|name| Path::new(".git").join(name)).collect();
        while let Some(at) = next.pop() {
            if repo.stat(&at).is_none() || found.len() >= GitState::FILES {
                continue;
            }
            let inside = repo.names(&at);
            if inside.is_empty() {
                found.insert(at.clone(), repo.digest(&at, GitState::MOST));
            }
            next.extend(inside.into_iter().map(|name| at.join(name)));
        }
        // An empty folder says nothing: git makes and removes them.
        found.retain(|_, digest| digest.is_some());
        found
    }
}

impl RepoCopy {
    fn deliver(&self, path: &str, name: &str, patches: &Path, changes: &mut Changes) -> std::io::Result<()> {
        let (copy, clone) = (Root::open(&self.copy)?, Root::open(&self.clone)?);
        // Before git runs there.
        let tidied = copy.tidy();
        if tidied.failed.contains(Path::new("")) {
            return Err(Error::other("its folder cannot be read"));
        }
        // What is about the whole repository goes first: a long list is cut.
        let mut left = Vec::new();
        // One listing that fails does not stop the others.
        let mut listed = |what: std::io::Result<Vec<PathBuf>>| {
            what.unwrap_or_else(|error| {
                changes
                    .left
                    .push(format!("{name}: some of what it made was not found ({error})"));
                Vec::new()
            })
        };
        let ignored = listed(self.list(
            path,
            &["ls-files", "-z", "-o", "-i", "--exclude-standard", "--directory"],
        ));
        let new = listed(self.list(path, &["ls-files", "-z", "-o", "--exclude-standard"]));
        let modules = listed(self.submodules(path, &copy, &clone));
        let large = listed(self.fetched_large_files(path, &copy, &clone));
        for relative in ignored.iter().chain(&modules).chain(&new) {
            let failed = |folder: &PathBuf| folder.starts_with(relative) || relative.starts_with(folder);
            let why = if tidied.failed.iter().any(failed) {
                "a folder in it cannot be read".to_string()
            } else {
                match clone.take(&copy, relative) {
                    Ok(Moved::Done) => continue,
                    Ok(Moved::Taken) if same(&copy, &clone, relative) => continue,
                    Ok(Moved::Taken) => "the folder already has one".to_string(),
                    Ok(Moved::Refused) => "it leads out of the folder".to_string(),
                    Err(error) => error.to_string(),
                }
            };
            left.push(format!("{name}/{}: not moved, {why}", relative.display()));
        }
        // Those in a folder that goes whole went with it, or stay out with it.
        let whole: HashSet<&Path> = ignored.iter().chain(&modules).map(PathBuf::as_path).collect();
        for relative in &tidied.empty {
            if relative.ancestors().any(|above| whole.contains(above)) {
                continue;
            }
            let why = match clone.make_folders(&copy, relative) {
                Ok(Moved::Done) => continue,
                Ok(Moved::Taken) => "the folder already has one".to_string(),
                Ok(Moved::Refused) => "it leads out of the folder".to_string(),
                Err(error) => error.to_string(),
            };
            left.push(format!("{name}/{}: not made, {why}", relative.display()));
        }
        for relative in &modules {
            changes.left.push(format!(
                "{name}/{}: a submodule, moved without its git folder",
                relative.display()
            ));
        }
        let git = GitState::read(&copy);
        if git.settings != self.git.settings {
            changes.left.push(format!(
                "{name}: its changes to git's own settings and hooks were left out"
            ));
        }
        if git.refs != self.git.refs {
            changes.left.push(format!(
                "{name}: the commits, branches and tags it made or fetched were left out"
            ));
        }
        if !large.is_empty() {
            changes.fetch.push(format!("git -C {} lfs pull", quoted(&self.clone)));
        }
        if let Err(error) = self.edits(path, name, patches, (&copy, &clone), &large, changes) {
            changes.left.push(format!(
                "{name}: its edits to tracked files could not be kept ({error})"
            ));
        }
        changes.left.append(&mut left);
        Ok(())
    }

    /// git over the copy's files, with the clone's own config and the index from before the run. `minimal`: the copy's
    /// files have new inodes, and their unchanged times and sizes are enough to skip reading each one. `timeout` ends
    /// it, with what it started, at [`GIT_LIMIT`].
    fn git(&self, path: &str) -> std::process::Command {
        let git = git_command(path, false, None);
        let mut command = process::command("timeout");
        command
            .args(["--signal=KILL", GIT_LIMIT])
            .arg(git.get_program())
            .args(git.get_args())
            .envs(git.get_envs().filter_map(|(name, value)| Some((name, value?))))
            .args(["-c", "core.checkStat=minimal", "-c", "core.trustctime=false"])
            .arg("--git-dir")
            .arg(self.clone.join(".git"))
            .arg("--work-tree")
            .arg(&self.copy)
            .current_dir(&self.copy)
            .env("GIT_INDEX_FILE", &self.index)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_NO_LAZY_FETCH", "1")
            .stdin(Stdio::null());
        command
    }

    fn output(&self, path: &str, args: &[&str]) -> std::io::Result<Vec<u8>> {
        answered(self.git(path).args(args).output()?)
    }

    /// The paths git lists with `args` (`-z`).
    fn list(&self, path: &str, args: &[&str]) -> std::io::Result<Vec<PathBuf>> {
        Ok(paths(&self.output(path, args)?))
    }

    /// The submodules the script filled and the clone has empty. git lists none of their files as new.
    fn submodules(&self, path: &str, copy: &Root, clone: &Root) -> std::io::Result<Vec<PathBuf>> {
        let staged = self.output(path, &["ls-files", "-z", "-s"])?;
        Ok(staged
            .split(|byte| *byte == 0)
            .filter(|entry| entry.starts_with(b"160000 "))
            .filter_map(|entry| entry.splitn(2, |byte| *byte == b'\t').nth(1))
            .map(|name| PathBuf::from(OsString::from_vec(name.to_vec())))
            .filter(|relative| !copy.is_empty_or_missing(relative) && clone.is_empty_or_missing(relative))
            .collect())
    }

    /// The files git LFS keeps that the script fetched, and that are pointers in the clone. git sees no difference
    /// between the two.
    fn fetched_large_files(&self, path: &str, copy: &Root, clone: &Root) -> std::io::Result<Vec<PathBuf>> {
        let mut large = self.list(path, &["ls-files", "-z", "--", ":(top,attr:filter=lfs)"])?;
        large.retain(|relative| {
            let size = clone
                .read(relative, LFS_POINTER_MOST)
                .filter(|pointer| pointer.starts_with(LFS_POINTER))
                .and_then(|pointer| {
                    let pointer = String::from_utf8(pointer).ok()?;
                    pointer
                        .lines()
                        .find_map(|line| line.strip_prefix("size ")?.parse::<i64>().ok())
                });
            size.is_some() && copy.stat(relative).map(|stat| stat.st_size) == size
        });
        Ok(large)
    }

    /// Keeps the script's edits to tracked files as a patch, and tells them; `large` ones are no edits.
    fn edits(
        &self,
        path: &str,
        name: &str,
        patches: &Path,
        (copy, clone): (&Root, &Root),
        large: &[PathBuf],
        changes: &mut Changes,
    ) -> std::io::Result<()> {
        const DIFF: [&str; 6] = [
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--no-color",
            "--ignore-submodules=all",
        ];
        let mut names: Vec<&str> = DIFF.to_vec();
        names.extend(["--name-only", "-z"]);
        let mut edited = self.list(path, &names)?;
        // An edit the clone has already is not news.
        edited.retain(|relative| !large.contains(relative) && !same(copy, clone, relative));
        edited.retain(|relative| {
            let fits = copy.stat(relative).is_none_or(|stat| stat.st_size as u64 <= COMPARED);
            if !fits {
                changes
                    .left
                    .push(format!("{name}/{}: its edit is too large to keep", relative.display()));
            }
            fits
        });
        if edited.is_empty() {
            return Ok(());
        }
        let patch = answered(
            self.git(path)
                .args(DIFF)
                .args(["--binary", "--"])
                .args(edited.iter().map(|relative| {
                    // The path itself, not a pattern.
                    let mut literal = OsString::from(":(top,literal)");
                    literal.push(relative);
                    literal
                }))
                .output()?,
        )?;
        crate::private_fs::create_dir_all(patches)?;
        let file = patches.join(format!("{name}.patch"));
        crate::private_fs::write(&file, &patch)?;
        changes
            .files
            .extend(edited.iter().map(|file| format!("{name}/{}", file.display())));
        changes.diff.push_str(&String::from_utf8_lossy(&patch));
        changes
            .apply
            .push(format!("git -C {} apply {}", quoted(&self.clone), quoted(&file)));
        Ok(())
    }
}

/// What a git run printed, or why it failed.
fn answered(out: std::process::Output) -> std::io::Result<Vec<u8>> {
    if out.status.success() {
        return Ok(out.stdout);
    }
    let why = String::from_utf8_lossy(&out.stderr);
    let why = why.lines().next().unwrap_or("git was stopped, or failed");
    Err(Error::other(why.to_string()))
}

/// The bytes `repos` take on their disk.
fn size_of(repos: &[&Path]) -> std::io::Result<u64> {
    let out = process::command("du")
        .args(["-sxcB1", "--"])
        .args(repos)
        .stdin(Stdio::null())
        .output()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .last()
        .and_then(|total| total.split_whitespace().next()?.parse().ok())
        .ok_or_else(|| Error::other("could not measure the repositories"))
}

/// Whether a disk with `free` bytes takes a copy of `size` and leaves room for what the script installs.
fn fits(size: u64, free: u64) -> bool {
    free >= size.saturating_add(LEFT_FREE)
}

/// `path` as one word of a shell command.
fn quoted(path: &Path) -> String {
    let text = path.to_string_lossy();
    if text.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)) {
        text.into_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// The paths of a `-z` listing, a folder's without its last `/`.
fn paths(listing: &[u8]) -> Vec<PathBuf> {
    listing
        .split(|byte| *byte == 0)
        .map(|name| name.strip_suffix(b"/").unwrap_or(name))
        .filter(|name| !name.is_empty())
        .map(|name| PathBuf::from(OsString::from_vec(name.to_vec())))
        .collect()
}

/// Whether the copy and the clone have the same there: both nothing, or alike in kind, content and who may run it.
fn same(copy: &Root, clone: &Root, relative: &Path) -> bool {
    let (one, two) = match (copy.stat(relative), clone.stat(relative)) {
        (None, None) => return true,
        (Some(one), Some(two)) => (one, two),
        _ => return false,
    };
    if one.st_mode & 0o170111 != two.st_mode & 0o170111 {
        return false;
    }
    if let (Some(one), Some(two)) = (copy.link(relative), clone.link(relative)) {
        return one == two;
    }
    one.st_size == two.st_size
        && copy
            .read(relative, COMPARED)
            .is_some_and(|text| clone.read(relative, COMPARED) == Some(text))
}

#[cfg(test)]
#[path = "setup_copy_tests.rs"]
mod tests;
