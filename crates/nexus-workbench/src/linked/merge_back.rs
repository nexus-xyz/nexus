//! A session's own branch back into the branch it was made from, on this computer: for a repository with no remote,
//! where no pull request can do it. The person asks for it through `finishSession`. No tool of an agent's and no
//! version 1 command calls it.
//!
//! The merge happens in the project's folder, with the checks of a subsession's ([`super::merge`]): it is refused when
//! either folder has changes that are not committed, when an agent works in one of them, or when the folder has another
//! branch checked out than the one the session was made from. A conflict is aborted. The session keeps its branch, its
//! worktree and its place in the list.

use std::path::{Path, PathBuf};

use crate::event::{ThreadStatus, WbEvent};
use crate::linked::merge::{MergeOutcome, Target, merge_into};
use crate::store::ThreadRecord;
use crate::{Result, Workbench, git, overlaps};

impl Workbench {
    /// Merges the branch of session `id`, which has no parent, into the one it was made from. What it refuses changes
    /// nothing. See the module's doc.
    pub async fn merge_back(&self, id: &str) -> Result<MergeOutcome> {
        self.checkpoint_written(id).await;
        let (target, recorded) = self.merge_back_target(&self.record(id)?)?;
        let outcome = nexus_task::spawn_blocking(move || {
            on_its_own_branch(&target)?;
            let onto = Some(made_from(&target.dir, &target.branch, &recorded)?);
            merge_into(&Target { onto, ..target })
        })
        .await
        .map_err(|error| error.to_string())??;
        if let MergeOutcome::Merged { branch, into, .. } = &outcome {
            let notice = WbEvent::notice(format!("Merged {branch} into {into} on this computer."));
            if let Err(error) = self.append(id, notice) {
                eprintln!("nexus-workbench: {id}: {error}");
            }
        }
        Ok(outcome)
    }

    /// Whether an agent is mid-turn in this project's folder, or in another project whose folder holds `dir` or sits
    /// inside it (a repository that is also its own project): it would see its files change under it.
    pub(crate) fn agents_work_in(&self, project_id: &str, dir: &Path) -> Result<bool> {
        Ok(self.threads()?.iter().any(|thread| {
            thread.worktree.is_none()
                && self.is_live(&thread.id)
                && thread.status != ThreadStatus::Idle
                && (thread.project_id == project_id
                    || self
                        .record(&thread.id)
                        .ok()
                        .and_then(|other| self.workdir(&other))
                        .is_some_and(|folder| overlaps(&folder, dir)))
        }))
    }

    /// Checks what git can not tell, and finds where the merge goes, and what the worktree was made from.
    fn merge_back_target(&self, session: &ThreadRecord) -> Result<(Target, String)> {
        let summary = &session.summary;
        let worktree = summary
            .worktree
            .as_ref()
            .filter(|_| !summary.side_chat)
            .ok_or_else(|| {
                "This session has no branch of its own to merge: it works in its project's folder.".to_string()
            })?;
        if worktree.review.is_some() {
            return Err("This session reviews a pull request: it has no branch of its own to merge.".into());
        }
        if self.in_turn(&summary.id)? {
            return Err("The agent is still working. Wait for its turn to end, or stop it, then merge.".into());
        }
        let project = self
            .store()
            .project(&summary.project_id)?
            .ok_or_else(|| "This session's project is no longer open.".to_string())?;
        let dir = crate::worktree_repo(Path::new(&project.path), Path::new(&worktree.path));
        if self.agents_work_in(&summary.project_id, &dir)? {
            return Err("Another agent works in the project's folder. Wait for its turn to end, then merge.".into());
        }
        let target = Target {
            message: format!("Merge \"{}\" ({})", summary.title, worktree.branch),
            dir,
            branch: worktree.branch.clone(),
            child_dir: (!worktree.removed).then(|| PathBuf::from(&worktree.path)),
            title: summary.title.clone(),
            folder: "The project's folder",
            onto: None,
        };
        Ok((target, worktree.base.clone()))
    }
}

/// Refuses when the session's folder left the session's branch: its later work would be missing from the merge.
fn on_its_own_branch(target: &Target) -> Result<()> {
    let Some(folder) = target.child_dir.as_deref().filter(|dir| dir.exists()) else {
        return Ok(());
    };
    match git::checked_out(folder) {
        Some(branch) if branch == target.branch => Ok(()),
        Some(branch) => Err(format!(
            "This session's folder has {branch} checked out, and the session's own branch is {}. Switch it back, then merge.",
            target.branch
        )),
        None => Err(format!(
            "This session's folder has no branch checked out (a detached HEAD). Switch it to {}, then merge.",
            target.branch
        )),
    }
}

/// The local branch that `branch` was made from: the one git keeps for its pull request, else `recorded`, what the
/// worktree was made from, without its remote.
fn made_from(repo: &Path, branch: &str, recorded: &str) -> Result<String> {
    git::check_ref_arg("branch", branch)?;
    let recorded = git::merge_base_branch(repo, branch).unwrap_or_else(|| recorded.to_string());
    if git::has_branch(repo, &recorded) {
        return Ok(recorded);
    }
    if git::is_commit_id(&recorded) {
        return Err(
            "This session was made from a commit and not from a branch, so there is none to merge into.".into(),
        );
    }
    let remotes = git::git(repo, &["remote"]).unwrap_or_default();
    let local = recorded
        .split_once('/')
        .filter(|(remote, _)| remotes.lines().any(|line| line == *remote))
        .map(|(_, local)| local);
    match local.filter(|local| git::has_branch(repo, local)) {
        Some(local) => Ok(local.to_string()),
        None => Err(format!(
            "The branch this session was made from, {recorded}, is not a local branch here."
        )),
    }
}

#[cfg(test)]
#[path = "merge_back_tests.rs"]
mod tests;
