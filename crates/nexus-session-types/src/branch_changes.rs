//! What a subsession's branch changed against the base it forked from, as one of its turns left it. Plain data;
//! `nexus_workbench::branch_changes` takes them from git.

use serde::{Deserialize, Serialize};

use crate::turn_files::FileStatus;

/// One file the branch changed. `added` and `removed` are lines; both are 0 for a binary file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    /// Relative to the worktree's top; a rename's new path.
    pub path: String,
    pub added: u32,
    pub removed: u32,
    pub status: FileStatus,
}

impl ChangedFile {
    /// Its status as one letter, as git writes it: `A`, `M`, `D` or `R`.
    pub fn letter(&self) -> char {
        match self.status {
            FileStatus::Added => 'A',
            FileStatus::Modified => 'M',
            FileStatus::Deleted => 'D',
            FileStatus::Renamed => 'R',
        }
    }
}

/// What a session's branch changed against its worktree's base, as one of its turns left it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchChanges {
    /// The files, in git's order (by path), at most `nexus_workbench::branch_changes::MAX_FILES_KEPT`.
    pub files: Vec<ChangedFile>,
    /// How many files changed in all, past the cap too.
    pub file_count: u32,
    /// Lines added and removed over every file, past the cap too.
    pub added: u32,
    pub removed: u32,
    /// Some of it was not committed when the turn ended: the worktree's files differed from its HEAD.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uncommitted: bool,
    /// The turn end (its `TurnEnd` event's seq in the session's log) they were taken at.
    pub seq: i64,
}

impl BranchChanges {
    /// The totals alone.
    pub fn stat(&self) -> DiffStat {
        DiffStat {
            files: self.file_count,
            added: self.added,
            removed: self.removed,
            uncommitted: self.uncommitted,
        }
    }
}

/// A branch's totals, as `list_sessions` gives them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffStat {
    /// Files changed.
    pub files: u32,
    pub added: u32,
    pub removed: u32,
    /// Some of it was not committed.
    #[serde(default)]
    pub uncommitted: bool,
}
