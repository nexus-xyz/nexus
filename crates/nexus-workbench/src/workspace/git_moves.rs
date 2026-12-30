//! Whether git's state moved in a folder, for the watch of its changes ([`super::changes::ChangesFeed`]): a commit, a
//! push, a fetch or another branch, from a shell or by the agent. No file of the folder has to change for that.
//!
//! A look asks the file system about git's own few files and folders, and runs no git until one of them changed. Git
//! puts a new file in the place of the old one, so the folder of a branch says when that branch moved.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::diff_source::{base_branch, head};
use crate::{git, repo_names};

/// When a file changed last, and its size. None: it is not there.
type Mark = Option<(SystemTime, u64)>;

/// A file system can give two changes the same time. After a change this fresh, the next look asks git again.
const FRESH: Duration = Duration::from_secs(2);

fn mark(path: &Path) -> Mark {
    let found = path.metadata().ok()?;
    // Every `git add` changes the time of a repository's own folder. Only whether it is there counts.
    if found.is_dir() && path.ends_with(".git") {
        return Some((SystemTime::UNIX_EPOCH, 0));
    }
    Some((found.modified().ok()?, found.len()))
}

/// What `getSessionGit` says of one repository, but for the files that are not committed. The branches are in no
/// order here: the answer sorts them by their last commit, which a commit in another worktree can change.
#[derive(Debug, PartialEq, Eq)]
struct Standing {
    head: Option<String>,
    branch: Option<String>,
    branches: BTreeSet<String>,
    upstream: Option<git::Tracking>,
    base: Option<git::Tracking>,
    base_branch: Option<String>,
}

impl Standing {
    /// `recorded`: the branch that the session's own worktree was made from. Such a session switches to no other
    /// branch, so the other ones are none of its state.
    fn of(dir: &Path, recorded: Option<&str>) -> Standing {
        let branches = match recorded {
            Some(_) => Vec::new(),
            None => git::local_branches(dir).unwrap_or_default(),
        };
        Standing {
            head: head(dir),
            branch: git::checked_out(dir),
            branches: branches.into_iter().collect(),
            upstream: git::tracking(dir),
            base: git::base_tracking(dir),
            base_branch: base_branch(dir, recorded),
        }
    }

    /// Of a repository inside a folder that has none.
    fn of_child(dir: &Path) -> Standing {
        Standing {
            head: head(dir),
            branch: git::branch(dir),
            branches: BTreeSet::new(),
            upstream: None,
            base: None,
            base_branch: None,
        }
    }
}

/// The folder and every one below it.
fn folders(folder: PathBuf, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            folders(entry.path(), into);
        }
    }
    into.push(folder);
}

/// What git writes when the state of the repository at `top` moves. A worktree has its own `HEAD`, and shares the rest.
fn written(top: &Path) -> Vec<PathBuf> {
    let Some((own, common)) = git::git_dirs(top) else {
        return Vec::new();
    };
    let mut files = vec![
        own.join("HEAD"),
        own.join("reftable/tables.list"),
        common.join("reftable/tables.list"),
        common.join("packed-refs"),
        // The branch that a branch tracks.
        common.join("config"),
    ];
    folders(common.join("refs/heads"), &mut files);
    folders(common.join("refs/remotes"), &mut files);
    files
}

#[derive(Default)]
pub(super) struct GitMoves {
    /// Git's files as they were before `standing` was read.
    marks: Vec<(PathBuf, Mark)>,
    /// One of them changed a moment before that look.
    fresh: bool,
    /// By the repository's name in the folder. The folder's own has none.
    standing: Option<Vec<(String, Standing)>>,
}

impl GitMoves {
    /// Whether git's state differs from the last look, or this is the first. `recorded`: the branch that the session's
    /// own worktree was made from.
    pub(super) fn moved(&mut self, dir: &Path, recorded: impl FnOnce() -> Option<String>) -> bool {
        let still = self.marks.iter().all(|(path, was)| mark(path) == *was);
        if self.standing.is_some() && still && !self.fresh {
            return false;
        }
        let whole = git::in_repo(dir);
        let children = if whole { Vec::new() } else { repo_names(dir) };
        let mut files = match whole {
            // It can get a repository, or lose its own.
            true => vec![dir.join(".git")],
            false => vec![dir.to_path_buf()],
        };
        match dir.ancestors().find(|top| git::is_repo(top)).filter(|_| whole) {
            Some(top) => files.extend(written(top)),
            None => files.extend(children.iter().flat_map(|name| written(&dir.join(name)))),
        }
        // Before git answers, so what moves meanwhile shows in the next look.
        self.marks = files.into_iter().map(|path| (path.clone(), mark(&path))).collect();
        let now = SystemTime::now();
        self.fresh = self.marks.iter().any(|(_, mark)| {
            mark.and_then(|(changed, _)| now.duration_since(changed).ok())
                .is_some_and(|age| age < FRESH)
        });
        let standing = match whole {
            true => vec![(String::new(), Standing::of(dir, recorded().as_deref()))],
            false => {
                let of = |name: String| {
                    let standing = Standing::of_child(&dir.join(&name));
                    (name, standing)
                };
                children.into_iter().map(of).collect()
            }
        };
        let moved = self.standing.as_ref() != Some(&standing);
        self.standing = Some(standing);
        moved
    }
}

#[cfg(test)]
#[path = "git_moves_tests.rs"]
mod tests;
