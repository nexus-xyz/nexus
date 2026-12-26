//! A cloud machine's setup script runs in its own copy of each repository, never in the clone the agent works in.
//!
//! The copies are under `~/.nexus` ([`COPIES`]), which only the host's user may enter. The run sees each copy at its
//! clone's own path, through a mount only it has ([`crate::setup_user::Mount`]). So what the script makes holds the
//! right paths (a Python environment's, for one), while the clone stays the host's.
//!
//! When the script ended and none of its processes is left, [`Copies::deliver`] moves what it made into the clones:
//! - what git ignores (`node_modules`, `.venv`): each whole, and only where the clone has nothing;
//! - other new files, one by one, also only where the clone has nothing;
//! - nothing named `.git`, at any depth, and nothing through a link: a link is moved as a link, and a clone's folder
//!   that is a link is never entered.
//!
//! Its edits to files git tracks are not applied: the agent may have the same file open. They are kept as a patch
//! ([`PATCHES`]) and told ([`Changes`]).
//!
//! git lists what is new with the clone's own config and an index taken before the run, so nothing the script wrote
//! into its copy's `.git` is ever read.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};

use super::git_command;
use crate::cloud_setup::Changes;
use crate::process;
use crate::project_env::Secrets;

/// Under the home folder: the copies of the run that goes on, in a folder of its own.
const COPIES: &str = ".nexus/setup-copies";

/// Under the home folder: one patch per repository whose tracked files the last setup changed.
const PATCHES: &str = ".nexus/setup-changes";

/// Under the home folder: what earlier runs moved into the clones ([`Made`]).
const MADE: &str = ".nexus/setup-made.json";

/// The paths told of each kind; the rest are counted.
const TOLD: usize = 20;

/// The part of the difference that is told. The patch holds all of it.
const DIFF_TOLD: usize = 6 * 1024;

/// git's listing of the files that are new and not ignored.
const NEW: [&str; 4] = ["ls-files", "-z", "-o", "--exclude-standard"];

/// git's difference of the tracked files, with nothing of the person's settings.
const DIFF: [&str; 6] = [
    "diff",
    "--no-ext-diff",
    "--no-textconv",
    "--no-renames",
    "--no-color",
    "--ignore-submodules=all",
];

/// A file's time and size. None: it is not there.
type Stamp = Option<(i64, i64, u64)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::symlink_metadata(path).ok()?;
    Some((meta.mtime(), meta.mtime_nsec(), meta.size()))
}

/// One repository of the run.
#[derive(Debug)]
pub(super) struct RepoCopy {
    /// The clone the agent works in.
    pub(super) clone: PathBuf,
    /// The run's own copy of it.
    pub(super) copy: PathBuf,
    /// The clone's index as it was before the run.
    index: PathBuf,
    /// The new and edited files the copy had before the run, with their stamps: a setup that runs again behind a
    /// session copies the agent's work too, and that is no work of the script's.
    before: BTreeMap<PathBuf, Stamp>,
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
    pub(super) fn make(home: &Path, run_id: &str, repos: &[&Path], path: &str) -> std::io::Result<Copies> {
        let root = home.join(COPIES).join(run_id);
        crate::private_fs::create_dir_all(&root)?;
        let mut copies = Copies {
            root,
            home: home.to_path_buf(),
            repos: Vec::new(),
        };
        let disk = std::fs::metadata(&copies.root)?.dev();
        for (at, repo) in repos.iter().enumerate() {
            // The clone's parts are moved in by name at the end, which needs one disk.
            if std::fs::symlink_metadata(repo)?.dev() != disk {
                return Err(std::io::Error::other(format!("{} is on another disk", repo.display())));
            }
            let mut made = RepoCopy {
                clone: repo.to_path_buf(),
                copy: copies.root.join(at.to_string()),
                index: copies.root.join(format!("{at}.index")),
                before: BTreeMap::new(),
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
                return Err(std::io::Error::other(why));
            }
            std::fs::copy(repo.join(".git/index"), &made.index)?;
            made.before = made.stamps(path)?;
            copies.repos.push(made);
        }
        Ok(copies)
    }

    /// Moves what the script made into the clones, and answers what it left out. Call it once none of the script's
    /// processes is left and the copies are the host's again. `path` is git's `PATH`; the difference that is told holds
    /// none of `secrets`.
    pub(super) fn deliver(&self, path: &str, secrets: &Secrets) -> Changes {
        let mut made = Made::read(&self.home);
        let mut changes = Changes::default();
        let patches = self.home.join(PATCHES);
        let _ = std::fs::remove_dir_all(&patches);
        for repo in &self.repos {
            let name = repo
                .clone
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Err(error) = repo.deliver(path, &name, &self.root, &patches, &mut made, &mut changes) {
                eprintln!("nexus-workbench: setup in {}: {error}", repo.clone.display());
                changes
                    .left
                    .push(format!("{name}: some of what it made could not be moved ({error})"));
            }
        }
        made.write(&self.home);
        // Before it is cut: a value cut in two would not be found.
        changes.diff = secrets.redact(&changes.diff);
        changes.shorten();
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

/// How one path went.
#[derive(Debug, PartialEq, Eq)]
enum Moved {
    Done,
    /// The clone has something there already.
    Taken,
    /// A folder on the way is a link, or the path is not a plain one inside the clone.
    Refused,
}

impl RepoCopy {
    fn deliver(
        &self,
        path: &str,
        name: &str,
        root: &Path,
        patches: &Path,
        made: &mut Made,
        changes: &mut Changes,
    ) -> std::io::Result<()> {
        let ignored = self.list(
            path,
            &["ls-files", "-z", "-o", "-i", "--exclude-standard", "--directory"],
        )?;
        let mut new = self.list(path, &NEW)?;
        new.retain(|relative| !self.was_there(relative));
        let modules = self.submodules(path)?;
        let mut taken = Vec::new();
        for relative in ignored.iter().chain(&modules).chain(&new) {
            match self.take(relative, root, made)? {
                Moved::Done => {}
                Moved::Taken => taken.push(relative),
                Moved::Refused => changes.left.push(format!(
                    "{name}/{}: not moved, it leads out of the folder",
                    relative.display()
                )),
            }
        }
        for relative in taken {
            changes.left.push(format!(
                "{name}/{}: not moved, the folder already has one",
                relative.display()
            ));
        }
        for relative in &modules {
            changes.left.push(format!(
                "{name}/{}: a submodule, moved without its git folder",
                relative.display()
            ));
        }
        if self.git_settings_changed() {
            changes.left.push(format!(
                "{name}: its changes to git's own settings and hooks were left out"
            ));
        }
        self.edits(path, name, patches, changes)
    }

    /// git over the copy's files, with the clone's own config and the index from before the run. `minimal`: the copy's
    /// files have new inodes, and their unchanged times and sizes are enough to skip reading each one.
    fn git(&self, path: &str) -> std::process::Command {
        let mut command = git_command(path, false, None);
        command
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
        let out = self.git(path).args(args).output()?;
        if out.status.success() {
            return Ok(out.stdout);
        }
        let why = String::from_utf8_lossy(&out.stderr);
        Err(std::io::Error::other(
            why.lines().next().unwrap_or("git failed").to_string(),
        ))
    }

    /// The paths git lists with `args` (`-z`).
    fn list(&self, path: &str, args: &[&str]) -> std::io::Result<Vec<PathBuf>> {
        Ok(paths(&self.output(path, args)?))
    }

    /// The submodules the script filled and the clone has empty. git lists none of their files as new.
    fn submodules(&self, path: &str) -> std::io::Result<Vec<PathBuf>> {
        let staged = self.output(path, &["ls-files", "-z", "-s"])?;
        Ok(staged
            .split(|byte| *byte == 0)
            .filter(|entry| entry.starts_with(b"160000 "))
            .filter_map(|entry| entry.splitn(2, |byte| *byte == b'\t').nth(1))
            .map(|name| PathBuf::from(OsString::from_vec(name.to_vec())))
            .filter(|relative| !is_empty_or_missing(&self.copy.join(relative)))
            .filter(|relative| is_empty_or_missing(&self.clone.join(relative)))
            .collect())
    }

    /// Moves `relative` from the copy into the clone, when the clone has nothing there, or has what an earlier run put
    /// there and nobody changed since.
    fn take(&self, relative: &Path, root: &Path, made: &mut Made) -> std::io::Result<Moved> {
        let plain = relative
            .components()
            .all(|part| matches!(part, Component::Normal(name) if !is_git(name)));
        if !plain || relative.as_os_str().is_empty() {
            return Ok(Moved::Refused);
        }
        let (from, to) = (self.copy.join(relative), self.clone.join(relative));
        let Ok(meta) = std::fs::symlink_metadata(&from) else {
            return Ok(Moved::Done);
        };
        match parents(&self.copy, &self.clone, relative)? {
            Moved::Done => {}
            other => return Ok(other),
        }
        if !is_empty_or_missing(&to) {
            if !made.unchanged(&to) {
                return Ok(Moved::Taken);
            }
            // Out of the way by name, never half removed: a run cut off here makes it again.
            let aside = root.join("replaced");
            let _ = std::fs::remove_dir_all(&aside);
            writable(&to)?;
            std::fs::rename(&to, &aside)?;
        }
        let mode = meta.permissions().mode();
        if meta.is_dir() {
            without_git(&from)?;
        }
        if let Some(parent) = from.parent() {
            writable(parent)?;
        }
        writable(&from)?;
        std::fs::rename(&from, &to)?;
        if meta.is_dir() {
            std::fs::set_permissions(&to, std::fs::Permissions::from_mode(mode))?;
        }
        made.add(&to);
        Ok(Moved::Done)
    }

    /// Whether the script changed the copy's git config or hooks. Only their bytes are compared.
    fn git_settings_changed(&self) -> bool {
        let differs = |file: &str| {
            std::fs::read(self.clone.join(".git").join(file)).ok()
                != std::fs::read(self.copy.join(".git").join(file)).ok()
        };
        differs("config") || differs("config.worktree") || super::hooks_of(&self.clone) != super::hooks_of(&self.copy)
    }

    /// The tracked files the copy has edited.
    fn edited(&self, path: &str) -> std::io::Result<Vec<PathBuf>> {
        let mut names: Vec<&str> = DIFF.to_vec();
        names.extend(["--name-only", "-z"]);
        self.list(path, &names)
    }

    /// The new and edited files of the copy now.
    fn stamps(&self, path: &str) -> std::io::Result<BTreeMap<PathBuf, Stamp>> {
        let mut files = self.list(path, &NEW)?;
        files.extend(self.edited(path)?);
        Ok(files
            .into_iter()
            .map(|relative| {
                let stamp = stamp(&self.copy.join(&relative));
                (relative, stamp)
            })
            .collect())
    }

    /// Whether the copy's `relative` is as it was before the run.
    fn was_there(&self, relative: &Path) -> bool {
        self.before
            .get(relative)
            .is_some_and(|before| *before == stamp(&self.copy.join(relative)))
    }

    /// Keeps the script's edits to tracked files as a patch, and tells them.
    fn edits(&self, path: &str, name: &str, patches: &Path, changes: &mut Changes) -> std::io::Result<()> {
        let mut edited = self.edited(path)?;
        edited.retain(|relative| !self.was_there(relative));
        // An edit the clone has already is not news.
        edited.retain(|relative| !same(&self.copy.join(relative), &self.clone.join(relative)));
        if edited.is_empty() {
            return Ok(());
        }
        let out = self
            .git(path)
            .args(DIFF)
            .args(["--binary", "--"])
            .args(edited.iter().map(|relative| {
                // The path itself, not a pattern.
                let mut literal = OsString::from(":(top,literal)");
                literal.push(relative);
                literal
            }))
            .output()?;
        if !out.status.success() {
            return Err(std::io::Error::other("git could not write the difference"));
        }
        crate::private_fs::create_dir_all(patches)?;
        let patch = patches.join(format!("{name}.patch"));
        crate::private_fs::write(&patch, &out.stdout)?;
        changes
            .files
            .extend(edited.iter().map(|file| format!("{name}/{}", file.display())));
        changes.diff.push_str(&String::from_utf8_lossy(&out.stdout));
        changes
            .apply
            .push(format!("git -C {} apply {}", quoted(&self.clone), quoted(&patch)));
        Ok(())
    }
}

impl Changes {
    /// Keeps what is told short enough for a message.
    fn shorten(&mut self) {
        for list in [&mut self.files, &mut self.left] {
            let more = list.len().saturating_sub(TOLD);
            if more > 0 {
                list.truncate(TOLD);
                list.push(format!("and {more} more"));
            }
        }
        if self.diff.len() > DIFF_TOLD {
            let mut cut = DIFF_TOLD;
            while !self.diff.is_char_boundary(cut) {
                cut -= 1;
            }
            self.diff.truncate(cut);
            self.diff.push_str("\n[the patch file has the rest]\n");
        }
    }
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

fn is_git(name: &std::ffi::OsStr) -> bool {
    name.eq_ignore_ascii_case(".git")
}

/// Makes the folders above `relative` that the clone lacks, as the copy has them. One that is a link, or no folder,
/// stops there: nothing is ever moved through it.
fn parents(copy: &Path, clone: &Path, relative: &Path) -> std::io::Result<Moved> {
    let mut at = PathBuf::new();
    for part in relative.parent().into_iter().flat_map(Path::components) {
        at.push(part);
        match std::fs::symlink_metadata(clone.join(&at)) {
            Ok(meta) if meta.is_dir() => {}
            Ok(meta) if meta.file_type().is_symlink() => return Ok(Moved::Refused),
            Ok(_) => return Ok(Moved::Taken),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let mode = std::fs::symlink_metadata(copy.join(&at))?.permissions().mode();
                std::fs::create_dir(clone.join(&at))?;
                // More files go in it: the owner may write.
                std::fs::set_permissions(clone.join(&at), std::fs::Permissions::from_mode(mode | 0o700))?;
            }
            Err(error) => return Err(error),
        }
    }
    Ok(Moved::Done)
}

fn is_empty_or_missing(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none()),
        Ok(_) => false,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Lets the owner change `path` when it is a folder: a package cache has folders nobody may write in, and moving one
/// changes it.
fn writable(path: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    let mode = meta.permissions().mode();
    if meta.is_dir() && mode & 0o700 != 0o700 {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode | 0o700))?;
    }
    Ok(())
}

/// Removes everything named `.git` under `folder`: git would run what its config names when the agent works there.
/// Links are not followed.
fn without_git(folder: &Path) -> std::io::Result<()> {
    let mut folders = vec![folder.to_path_buf()];
    while let Some(at) = folders.pop() {
        for entry in std::fs::read_dir(&at)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if is_git(&entry.file_name()) {
                writable(&at)?;
                if kind.is_dir() {
                    remove(&entry.path());
                    if entry.path().exists() {
                        return Err(std::io::Error::other("a nested git folder could not be removed"));
                    }
                } else {
                    std::fs::remove_file(entry.path())?;
                }
            } else if kind.is_dir() {
                folders.push(entry.path());
            }
        }
    }
    Ok(())
}

/// Whether two files are the same: both missing, or alike in kind, content and who may run them.
fn same(one: &Path, two: &Path) -> bool {
    match (std::fs::symlink_metadata(one), std::fs::symlink_metadata(two)) {
        (Err(_), Err(_)) => true,
        (Ok(a), Ok(b)) if a.is_file() && b.is_file() => {
            a.len() == b.len()
                && a.permissions().mode() & 0o111 == b.permissions().mode() & 0o111
                && std::fs::read(one).ok() == std::fs::read(two).ok()
        }
        (Ok(a), Ok(b)) if a.file_type().is_symlink() && b.file_type().is_symlink() => {
            std::fs::read_link(one).ok() == std::fs::read_link(two).ok()
        }
        _ => false,
    }
}

/// What earlier runs moved into the clones, each with its time and size then: a run again (Try again after a failure)
/// replaces what the failed one made, and nothing anybody changed since.
#[derive(Default, Serialize, Deserialize)]
struct Made(BTreeMap<PathBuf, (i64, i64, u64)>);

impl Made {
    fn read(home: &Path) -> Made {
        std::fs::read(home.join(MADE))
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    fn write(&self, home: &Path) {
        let written = serde_json::to_vec(self)
            .map_err(std::io::Error::other)
            .and_then(|text| crate::private_fs::write(&home.join(MADE), &text));
        if let Err(error) = written {
            eprintln!("nexus-workbench: could not write ~/{MADE}: {error}");
        }
    }

    fn unchanged(&self, path: &Path) -> bool {
        self.0.get(path).is_some_and(|made| Some(*made) == stamp(path))
    }

    fn add(&mut self, path: &Path) {
        if let Some(stamp) = stamp(path) {
            self.0.insert(path.to_path_buf(), stamp);
        }
    }
}

#[cfg(test)]
#[path = "setup_copy_tests.rs"]
mod tests;
