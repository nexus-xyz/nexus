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
//! git lists what is new with a git folder of the host's own and an index taken before the run: no settings of the
//! person's, the clone's or the script's count, so git starts no other program. Each git run has a limit
//! ([`GIT_LIMIT`]).
//!
//! What was in a clone when its copy was made, and is gone from it at the end, was removed meanwhile and does not come
//! back.
//!
//! A run again beside the agent ([`Copies::make`] with commits) gets the repositories as they were when the first one
//! began: that commit's files, its history, and git's settings of that moment ([`Began`]). Its git folder is a new one:
//! other branches, tags, submodules and what git LFS keeps are not in it, nor is any object the commit does not lead to.
//!
//! A script that fails delivers nothing. The next run then starts from the clone as it was; the package caches in the
//! setup user's home keep it fast.

mod beneath;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::io::Error;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use beneath::{Moved, Root};

use super::{Began, git_command};
use crate::cloud_setup::Changes;
use crate::process;
use crate::project_env::Secrets;

/// Under the home folder: the copies of the run that goes on, in a folder of its own.
const COPIES: &str = ".nexus/setup-copies";

/// Under the home folder: one patch per repository whose tracked files the last setup changed.
const PATCHES: &str = ".nexus/setup-changes";

/// The longest one git run over a copy may take, in seconds.
const GIT_LIMIT: &str = "120";

/// The largest file that is read to compare it, or kept as a patch.
const COMPARED: u64 = 8 * 1024 * 1024;

/// What a disk must have free beside the copies, for what the script installs.
const LEFT_FREE: u64 = 5 * 1024 * 1024 * 1024;

/// Why something that a clone had before the run stays out.
const REMOVED: &str = "it was removed from the folder while the setup ran";

/// How `git diff` runs: it starts no program and tells of files alone.
const DIFF: [&str; 6] = [
    "diff",
    "--no-ext-diff",
    "--no-textconv",
    "--no-renames",
    "--no-color",
    "--ignore-submodules=all",
];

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
    /// The host's own git folder for it, with no settings.
    plain: PathBuf,
    /// The clone's settings and refs as they were before the run.
    git: GitState,
    /// What was in the copy before the run, and whether it was a folder that held something.
    before: HashMap<PathBuf, bool>,
    /// The tracked files that differed from the index already, as they were.
    differed: HashMap<PathBuf, Option<Vec<u8>>>,
}

/// The copies of one run. Dropping it removes them.
#[derive(Debug)]
pub(super) struct Copies {
    root: PathBuf,
    home: PathBuf,
    pub(super) repos: Vec<RepoCopy>,
}

impl Copies {
    /// Copies each of `repos` for run `run_id`; with `began`, as each was there. `path` is git's `PATH`.
    /// An error leaves nothing.
    pub(super) fn make(
        home: &Path,
        run_id: &str,
        repos: &[&Path],
        began: Option<&[Began]>,
        path: &str,
    ) -> std::io::Result<Copies> {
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
        if began.is_some_and(|began| began.len() != repos.len()) {
            return Err(Error::other("the repositories are not those it began with"));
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
                plain: copies.root.join(format!("{at}.git")),
                git: GitState::default(),
                before: HashMap::new(),
                differed: HashMap::new(),
            };
            match began {
                None => {
                    copy_all(repo, &made.copy)?;
                    std::fs::copy(repo.join(".git/index"), &made.index)?;
                    made.make_plain_git(path)?;
                }
                Some(began) => {
                    made.make_plain_git(path)?;
                    made.go_back_to(&began[at], path)?;
                }
            }
            let copy = Root::open(&made.copy)?;
            made.git = GitState::read(&copy);
            made.before = copy.all()?;
            made.differed = made
                .edited(path)?
                .into_iter()
                .map(|relative| {
                    let was = state_of(&copy, &relative, COMPARED);
                    (relative, was)
                })
                .collect();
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
    /// The most that is read, and the most files.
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
        let mut most = GitState::MOST;
        while let Some(at) = next.pop() {
            let Some(size) = repo.stat(&at).map(|stat| stat.st_size as u64) else {
                continue;
            };
            if found.len() >= GitState::FILES {
                continue;
            }
            let mut inside = repo.names(&at);
            // The same files are read each time, however the disk orders them.
            inside.sort();
            if inside.is_empty() {
                let state = state_of(repo, &at, most);
                if size <= most {
                    most -= size;
                }
                found.insert(at.clone(), state);
            }
            next.extend(inside.into_iter().map(|name| at.join(name)));
        }
        // An empty folder says nothing: git makes and removes them.
        found.retain(|_, digest| digest.is_some());
        found
    }
}

impl RepoCopy {
    /// Makes [`RepoCopy::plain`]: a git folder that knows the clone's objects and what it ignores, and no setting.
    fn make_plain_git(&self, path: &str) -> std::io::Result<()> {
        let git_dir = self.clone.join(".git");
        self.init(path, &["--bare"], &self.plain)?;
        std::fs::create_dir_all(self.plain.join("info"))?;
        let mut taken: Vec<PathBuf> = ["info/exclude", "info/attributes"].map(PathBuf::from).to_vec();
        // An index may name a second file with most of its entries.
        for entry in std::fs::read_dir(&git_dir)?.flatten() {
            if entry.file_name().to_string_lossy().starts_with("sharedindex.") {
                taken.push(entry.file_name().into());
            }
        }
        for name in taken {
            match std::fs::copy(git_dir.join(&name), self.plain.join(&name)) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    /// Makes a new repository at `at`, with the clone's kind of object names and none of its settings.
    fn init(&self, path: &str, args: &[&str], at: &Path) -> std::io::Result<()> {
        let format = answered(
            git_command(path, false, None)
                .arg("--git-dir")
                .arg(self.clone.join(".git"))
                .args(["rev-parse", "--show-object-format"])
                .stdin(Stdio::null())
                .output()?,
        )?;
        let mut init = git_command(path, false, None);
        without_settings(&mut init);
        init.args(["init", "--quiet", "--template="])
            .args(args)
            .arg(format!("--object-format={}", String::from_utf8_lossy(&format).trim()))
            .arg(at)
            .stdin(Stdio::null());
        answered(init.output()?)?;
        Ok(())
    }

    /// Makes the copy the repository as it was with `began`: a new git folder with that commit's history alone and the
    /// settings of that moment, and its files as git stores them.
    fn go_back_to(&self, began: &Began, path: &str) -> std::io::Result<()> {
        let commit = began.commit.as_str();
        // Not in a list of arguments that git could read as an option.
        if commit.is_empty() || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(Error::other("the commit it began with is not known"));
        }
        self.init(path, &[], &self.copy)?;
        let git_dir = self.copy.join(".git");
        std::fs::write(git_dir.join("config"), &began.settings)?;
        // Where the history ended then: the clone may have more of it by now.
        if let Some(shallow) = &began.shallow {
            for folder in [&self.plain, &git_dir] {
                std::fs::write(folder.join("shallow"), shallow)?;
            }
        }
        self.pack_history(commit, &git_dir.join("objects/pack"), path)?;
        // The script itself, which the host wrote for this run. Only the primary has it.
        match std::fs::copy(self.clone.join(super::SAVED_SETUP), self.copy.join(super::SAVED_SETUP)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        std::fs::write(git_dir.join("HEAD"), format!("{commit}\n"))?;
        self.output(path, &["read-tree", "--reset", "-u", commit])?;
        std::fs::copy(&self.index, git_dir.join("index"))?;
        if super::take_out_planted_config(&self.copy, path).clean {
            Ok(())
        } else {
            Err(Error::other("its git folder could not be cleaned"))
        }
    }

    /// Packs `commit` and all it leads to into the folder `into`, and nothing else the clone has.
    fn pack_history(&self, commit: &str, into: &Path, path: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(into)?;
        // A clone may have left files out that git gets when they are needed.
        let mut pack = self
            .git(path)
            .args(["pack-objects", "--quiet", "--revs", "--missing=allow-any"])
            .arg(into.join("pack"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        // Its input ends here. git says itself why it did not take it.
        let _ = pack
            .stdin
            .take()
            .map(|mut input| std::io::Write::write_all(&mut input, format!("{commit}\n").as_bytes()));
        let name = answered(pack.wait_with_output()?)?;
        let name = String::from_utf8_lossy(&name).trim().to_string();
        // Marks that something may be missing. Without a remote to get it from, git does not look at it.
        std::fs::write(into.join(format!("pack-{name}.promisor")), "")
    }

    /// Whether `relative` was there before the run and somebody removed it from the clone meanwhile.
    fn removed(&self, clone: &Root, relative: &Path) -> bool {
        match self.before.get(relative) {
            None => false,
            Some(held) => clone.stat(relative).is_none() || *held && clone.is_empty_or_missing(relative),
        }
    }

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
            } else if self.removed(&clone, relative) {
                REMOVED.to_string()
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
            let why = if self.removed(&clone, relative) {
                REMOVED.to_string()
            } else {
                match clone.make_folders(&copy, relative) {
                    Ok(Moved::Done) => continue,
                    Ok(Moved::Taken) => "the folder already has one".to_string(),
                    Ok(Moved::Refused) => "it leads out of the folder".to_string(),
                    Err(error) => error.to_string(),
                }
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

    /// git over the copy's files, with no settings but the host's ([`RepoCopy::plain`]), the clone's objects and the index
    /// from before the run. A file that a filter changes counts as git finds it on the disk. `minimal`: the copy's files
    /// have new inodes, and their unchanged times and sizes are enough to skip reading each one. `timeout` ends it, with
    /// what it started, at [`GIT_LIMIT`].
    fn git(&self, path: &str) -> std::process::Command {
        let mut git = git_command(path, false, None);
        without_settings(&mut git);
        let mut command = process::command("timeout");
        command
            .args(["--signal=KILL", GIT_LIMIT])
            .arg(git.get_program())
            .args(git.get_args())
            .envs(git.get_envs().filter_map(|(name, value)| Some((name, value?))))
            .args(["-c", "core.checkStat=minimal", "-c", "core.trustctime=false"])
            .arg("--git-dir")
            .arg(&self.plain)
            .arg("--work-tree")
            .arg(&self.copy)
            .current_dir(&self.copy)
            .env("GIT_OBJECT_DIRECTORY", self.clone.join(".git/objects"))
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

    /// The tracked files whose content in the copy is not the index's.
    fn edited(&self, path: &str) -> std::io::Result<Vec<PathBuf>> {
        let mut names: Vec<&str> = DIFF.to_vec();
        names.extend(["--name-only", "-z"]);
        self.list(path, &names)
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
        let mut edited = self.edited(path)?;
        // What differed before the run is not the script's, and an edit the clone has already is not news.
        edited.retain(|relative| {
            !large.contains(relative)
                && self
                    .differed
                    .get(relative)
                    .is_none_or(|was| *was != state_of(copy, relative, COMPARED))
                && !same(copy, clone, relative)
        });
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

/// Keeps `git` from every settings file but its repository's own.
fn without_settings(git: &mut std::process::Command) {
    git.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ATTR_NOSYSTEM", "1");
}

/// Copies the folder `from` to `to`. `--reflink`: a disk that can share the blocks copies no data.
fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let out = process::command("cp")
        .args(["-a", "--reflink=auto", "-T", "--"])
        .arg(from)
        .arg(to)
        .stdin(Stdio::null())
        .output()?;
    if out.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&out.stderr);
    Err(Error::other(why.lines().next().unwrap_or("cp failed").to_string()))
}

/// The content of the file or link `relative`, its kind and who may run it, as one digest. A file of more than `most`
/// bytes is not read: its size and time stand for its content. None for anything else.
fn state_of(repo: &Root, relative: &Path, most: u64) -> Option<Vec<u8>> {
    let stat = repo.stat(relative)?;
    let mut state = (stat.st_mode & 0o170111).to_le_bytes().to_vec();
    if stat.st_size as u64 > most {
        // A folder has no content to stand for.
        (stat.st_mode & 0o170000 == 0o100000).then_some(())?;
        state.extend(
            [stat.st_size, stat.st_mtime, stat.st_mtime_nsec as i64]
                .map(i64::to_le_bytes)
                .concat(),
        );
    } else {
        state.extend(repo.link(relative).or_else(|| repo.digest(relative, most))?);
    }
    Some(state)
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
    // The sizes first: a file of another size is not read.
    one.st_size == two.st_size
        && state_of(copy, relative, COMPARED).is_some_and(|state| state_of(clone, relative, COMPARED) == Some(state))
}

#[cfg(test)]
#[path = "setup_copy_tests.rs"]
mod tests;
