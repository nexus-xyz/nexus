//! Which sessions' branches would conflict with each other, before anyone merges them.
//!
//! Sessions that work at the same time each have a worktree of their own, so they never overwrite each other's files.
//! They can still change the same lines, and today that shows only when the second one is merged. This asks git to
//! merge every two of them in memory ([`git::merge_conflicts`]).
//!
//! What is compared is each worktree as it is now, committed or not: the commit a checkpoint would make
//! ([`git::snapshot`]), under no ref. The session's files, index and branch stay as they are. A new file follows the
//! checkpoint's rule, so a cache folder or a big file is not seen. Attempts at one task are not compared: the person
//! keeps only one of them.

use std::path::PathBuf;

use crate::git;

/// The most sessions of one repository compared: every two of them cost one git run, so 190 runs at most.
const MOST: usize = 20;

/// A session with a branch of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub session: String,
    /// Its worktree.
    pub dir: PathBuf,
    pub branch: String,
    /// Shared by the attempts at one task, of which only one is kept.
    pub attempt_of: Option<String>,
}

/// Two sessions whose branches would not merge by themselves, and the files where they would stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    pub first: String,
    pub second: String,
    pub files: Vec<String>,
}

/// Every two of `candidates` that would conflict, in the order given. Only sessions of one repository are compared. A
/// session git cannot answer for (its worktree or branch is gone, or git is older than 2.38) is in no clash: the
/// merge itself still checks.
pub fn scan(candidates: &[Candidate]) -> Vec<Clash> {
    let mut known: Vec<(&Candidate, PathBuf)> = Vec::new();
    for candidate in candidates {
        let Some(repository) = repository(candidate) else {
            continue;
        };
        if known.iter().filter(|(_, held)| *held == repository).count() < MOST {
            known.push((candidate, repository));
        }
    }
    // One picture of each worktree, and only where there is another to compare it with.
    let tips: Vec<Option<String>> = known
        .iter()
        .map(|(candidate, repository)| {
            let alone = known.iter().filter(|(_, held)| held == repository).count() < 2;
            (!alone).then(|| tip(candidate))
        })
        .collect();
    let mut clashes = Vec::new();
    for (at, (first, repository)) in known.iter().enumerate() {
        for (after, (second, other)) in known[at + 1..].iter().enumerate() {
            let same_task = first.attempt_of.is_some() && first.attempt_of == second.attempt_of;
            if repository != other || first.branch == second.branch || same_task {
                continue;
            }
            let (Some(ours), Some(theirs)) = (&tips[at], &tips[at + 1 + after]) else {
                continue;
            };
            match git::merge_conflicts(&first.dir, ours, theirs) {
                Ok(files) if !files.is_empty() => clashes.push(Clash {
                    first: first.session.clone(),
                    second: second.session.clone(),
                    files,
                }),
                Ok(_) => {}
                Err(error) => eprintln!("Could not compare {} with {}: {error}", first.branch, second.branch),
            }
        }
    }
    clashes
}

/// The commit that stands for `candidate`'s work now. When git cannot take the picture, what its branch has.
fn tip(candidate: &Candidate) -> String {
    git::snapshot(&candidate.dir).unwrap_or_else(|error| {
        eprintln!("Could not read the work in {}: {error}", candidate.dir.display());
        candidate.branch.clone()
    })
}

/// The folder every worktree of `candidate`'s repository shares.
fn repository(candidate: &Candidate) -> Option<PathBuf> {
    let common = git::git(&candidate.dir, &["rev-parse", "--git-common-dir"]).ok()?;
    std::fs::canonicalize(candidate.dir.join(common)).ok()
}

#[cfg(test)]
#[path = "conflict_radar_tests.rs"]
mod tests;
