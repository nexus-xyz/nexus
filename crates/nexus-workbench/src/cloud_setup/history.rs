//! Which repository cloned into each folder of the setup, so a clone's history fetch asks that repository's token
//! source, and never that of another repository that wanted the same folder (#2329). Saved with the setup's state, so
//! a host that restarts during the setup script still knows it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Setup, save};
use crate::clone::{HistoryToken, HistoryTokens};

/// A folder of the setup and the repository (`owner/name`) whose clone is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ClonedBy {
    pub(super) path: PathBuf,
    pub(super) repo: String,
}

impl Setup {
    /// `repo`'s clone is in `path` now: its history fetch asks `repo`'s token source.
    pub(super) fn cloned_into(&self, path: &Path, repo: &str) {
        let mut inner = self.inner();
        inner.cloned_by.retain(|cloned| cloned.path != path);
        inner.cloned_by.push(ClonedBy {
            path: path.to_path_buf(),
            repo: repo.to_string(),
        });
        let state = if inner.cloned { "setup" } else { "cloning" };
        save(&inner, state);
    }

    /// Each folder with the token source of the repository that cloned into it. A folder whose repository has no source
    /// here is left out: its fetch uses no new token.
    pub(super) fn history_tokens(&self) -> HistoryTokens {
        let inner = self.inner();
        let source = |repo: &str| {
            if inner
                .repo
                .as_deref()
                .is_some_and(|primary| primary.eq_ignore_ascii_case(repo))
            {
                return inner.token.clone();
            }
            inner
                .siblings
                .iter()
                .find(|sibling| sibling.repo.eq_ignore_ascii_case(repo))
                .map(|sibling| sibling.token.clone())
        };
        HistoryTokens::new(
            inner
                .cloned_by
                .iter()
                .filter_map(|cloned| {
                    Some(HistoryToken {
                        folder: cloned.path.clone(),
                        repo: cloned.repo.clone(),
                        source: source(&cloned.repo)?,
                    })
                })
                .collect(),
        )
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
