//! A subsession's work back into its parent (board P4, and P1 steps 5-6): merge its branch into the branch checked out
//! where the parent works ([`Workbench::merge_subsession`]), drop it ([`Workbench::discard_subsession`]), or keep one
//! attempt of a fan-out and drop the others ([`Workbench::keep_subsession`]). The desktop's result and compare cards
//! call them through `wb_subsession_merge`, `wb_subsession_discard` and `wb_subsession_keep`. Agents already have git,
//! so they get no tool for it.
//!
//! A merge never leaves the parent's folder mid-merge. It is refused before git runs when the parent's agent is in a
//! turn, when the parent's folder has tracked changes it did not commit or a merge of its own under way, when the
//! subsession is in a turn, or when the subsession left work uncommitted (a merge of its branch would leave that out).
//! Untracked files in the parent's folder do not refuse it: when the merge would overwrite one, git refuses before it
//! changes anything. On a conflict the merge is aborted (`git merge --abort`) and the conflicting paths come back
//! ([`MergeOutcome::Conflict`]). The merge commit names the subsession, and a notice in the parent's log says so.
//!
//! A discard stops the subsession (and the ones it started) if it runs, with no halt, then archives it as the archive
//! path does: its worktree then follows the cleanup rules, and its branch is kept for them.

#[path = "merge_checked.rs"]
mod merge_checked;

pub use merge_checked::{
    CHECKED_KEEP_FEATURE, KeepCheckedArgs, KeepUndo, KeptChecked, MergePreview, MergePreviewStatus, STALE_CHILD_HEAD,
    STALE_PARENT_HEAD, SiblingError, UndoKeepArgs, UndoneKeep, active_compare_keeps, is_stale_head_error,
};

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::event::{ThreadSummary, WbEvent};
use crate::store::ThreadRecord;
use crate::{Result, ThreadPatch, Workbench, git};

/// What a merge did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MergeOutcome {
    /// The subsession's branch is merged: `commit` is the merge commit on `into`.
    #[serde(rename_all = "camelCase")]
    Merged {
        branch: String,
        into: String,
        commit: String,
    },
    /// `into` already has every commit of the subsession's branch: nothing to merge.
    #[serde(rename_all = "camelCase")]
    UpToDate { branch: String, into: String },
    /// The merge conflicted in `paths`, and was aborted: the parent's folder is as it was.
    #[serde(rename_all = "camelCase")]
    Conflict {
        branch: String,
        into: String,
        paths: Vec<String>,
    },
}

/// What "Keep this one" did: the kept attempt's merge, and the siblings it archived (none after a conflict).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub merge: MergeOutcome,
    pub discarded: Vec<String>,
}

/// The merge commit's message: it names the subsession and its branch.
pub fn merge_message(title: &str, branch: &str) -> String {
    format!("Merge subsession \"{title}\" ({branch})")
}

/// The notice the parent's log gets after a merge.
pub fn merged_notice(title: &str, branch: &str, into: &str) -> String {
    format!("Merged subsession \"{title}\" ({branch}) into {into}.")
}

/// Where a merge goes: the folder where the parent works, and the repository the subsession's branch lives in, which
/// must be the same one.
pub(super) struct Target {
    pub(super) dir: PathBuf,
    pub(super) branch: String,
    pub(super) child_dir: Option<PathBuf>,
    pub(super) title: String,
}

impl Workbench {
    /// Merges subsession `child_id`'s branch into the branch checked out where its parent works: the parent's
    /// worktree, else the repository the subsession's worktree was made from (its project's folder, or the repository
    /// chosen in a folder of several). Refusals change nothing; a conflict is aborted. See the module's doc.
    pub async fn merge_subsession(&self, child_id: &str) -> Result<MergeOutcome> {
        self.checkpoint_written(child_id).await;
        let child = self.record(child_id)?;
        let target = self.merge_target(&child)?;
        let outcome = nexus_task::spawn_blocking(move || merge_into(&target))
            .await
            .map_err(|error| error.to_string())??;
        if let MergeOutcome::Merged { branch, into, .. } = &outcome
            && let Some(parent) = child.summary.parent_thread_id.as_deref()
        {
            let text = merged_notice(&child.summary.title, branch, into);
            if let Err(error) = self.append(parent, WbEvent::notice(text)) {
                eprintln!("nexus-workbench: {parent}: {error}");
            }
        }
        Ok(outcome)
    }

    /// Drops subsession `child_id`: stops it and the sessions it started if they run, with no halt, then archives it.
    /// The person can restore it from the archive. True when its agent's process was running.
    pub fn discard_subsession(&self, child_id: &str) -> Result<bool> {
        let child = self.record(child_id)?;
        if child.summary.parent_thread_id.is_none() {
            return Err("This session is not a subsession.".into());
        }
        let running = self.is_live(child_id);
        self.stop_tree(child_id, None)?;
        if !child.summary.archived {
            self.update(
                child_id,
                ThreadPatch {
                    archived: Some(true),
                    ..ThreadPatch::default()
                },
            )?;
        }
        Ok(running)
    }

    /// "Keep this one": merges attempt `child_id` into its parent, then discards its siblings of the same fan-out
    /// (same parent, `group_id` and task, [`siblings`]) that are not archived yet. After a conflict nothing is
    /// discarded. Serialized per parent so concurrent keeps cannot merge and archive each other.
    pub async fn keep_subsession(&self, child_id: &str) -> Result<Kept> {
        let preview = self.preview_subsession_merge(child_id).await?;
        if let MergePreviewStatus::Unavailable { reason } = preview.status {
            return Err(reason);
        }
        let args = KeepCheckedArgs {
            expected_parent_head: preview.parent_head.unwrap_or_default(),
            expected_parent_branch: preview.parent_branch.unwrap_or_default(),
            expected_child_head: preview.child_head.unwrap_or_default(),
            expected_child_snapshot: None,
            commit_uncommitted: false,
        };
        let kept = self.keep_subsession_checked(child_id, args).await?;
        Ok(Kept {
            merge: kept.merge,
            discarded: kept.discarded,
        })
    }

    /// The task subsession `id` was started on: its first message's text, the prompt its parent's `start_session`
    /// gave, trimmed. None while its log has none (it is still being set up), or it can't be read.
    pub(super) fn first_task(&self, id: &str) -> Option<String> {
        // Its first message comes right after its setup's events: a short read finds it.
        const FIRST_EVENTS: usize = 64;
        self.reader()
            .event_texts_after(id, 0, FIRST_EVENTS)
            .ok()?
            .into_iter()
            .filter_map(|event| serde_json::from_str::<WbEvent>(&event.body).ok())
            .find_map(|event| match event {
                WbEvent::User { text, .. } => Some(text.trim().to_string()),
                _ => None,
            })
    }

    /// Whether session `id`'s agent is in a turn: running, starting, or waiting on an approval.
    fn in_turn(&self, id: &str) -> Result<bool> {
        let live = self.live(id).is_some_and(|live| !live.state().turns.is_empty());
        Ok(live || self.record(id)?.summary.status.busy())
    }

    /// Checks everything a merge of `child` needs that git does not check itself, and finds where it goes.
    fn merge_target(&self, child: &ThreadRecord) -> Result<Target> {
        let summary = &child.summary;
        let parent_id = summary
            .parent_thread_id
            .as_deref()
            .ok_or_else(|| "This session is not a subsession.".to_string())?;
        let parent = self.record(parent_id)?;
        let target = self.resolve_target(child, &parent)?;
        if self.in_turn(&summary.id)? {
            return Err(format!(
                "\"{}\" is still working. Wait for its turn to end, or stop it, then merge.",
                summary.title
            ));
        }
        if self.in_turn(parent_id)? {
            return Err("The parent's agent is in a turn. Merge once its turn ends, or stop it first.".into());
        }
        Ok(target)
    }

    /// Resolves where `child`'s branch merges into `parent`, without checking whether either session is in a turn.
    pub(super) fn resolve_target(&self, child: &ThreadRecord, parent: &ThreadRecord) -> Result<Target> {
        let summary = &child.summary;
        if summary.cross_project {
            return Err(
                "This subsession works in another project: its branch is not in its parent's repository.".into(),
            );
        }
        let worktree = summary.worktree.as_ref().ok_or_else(|| {
            "This subsession has no branch of its own to merge: it works in its project's folder.".to_string()
        })?;
        if worktree.review.is_some() {
            return Err("This subsession reviews a pull request: it has no branch of its own to merge.".into());
        }
        let child_project = self
            .store()
            .project(&summary.project_id)?
            .ok_or_else(|| "This subsession's project is no longer open.".to_string())?;
        let repository = crate::worktree_repo(Path::new(&child_project.path), Path::new(&worktree.path));
        let dir = match &parent.summary.worktree {
            Some(own) if own.removed => {
                return Err("The parent's worktree was removed: there is no folder to merge into.".into());
            }
            Some(own) => {
                let parent_project = self
                    .store()
                    .project(&parent.summary.project_id)?
                    .ok_or_else(|| "The parent's project is no longer open.".to_string())?;
                let own_repository = crate::worktree_repo(Path::new(&parent_project.path), Path::new(&own.path));
                if !same_folder(&own_repository, &repository) {
                    return Err(
                        "The parent works in another repository than this subsession: its branch is not there.".into(),
                    );
                }
                PathBuf::from(&own.path)
            }
            None => repository,
        };
        Ok(Target {
            dir,
            branch: worktree.branch.clone(),
            child_dir: (!worktree.removed).then(|| PathBuf::from(&worktree.path)),
            title: summary.title.clone(),
        })
    }
}

/// `child`'s siblings in its fan-out that are not archived: the same parent, the same `group_id`, and the same task
/// (`task`: a session's first prompt, as its parent gave it). One turn may start several subsessions on different tasks;
/// only those on one task are attempts at it. None when it has no group, or no task is known.
pub fn siblings(
    threads: &[ThreadSummary],
    child: &ThreadSummary,
    task: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let Some(group) = child.group_id.as_deref() else {
        return vec![];
    };
    if super::compare::is_person_compare(child) {
        return threads
            .iter()
            .filter(|other| {
                other.id != child.id
                    && !other.dormant()
                    && other.parent_thread_id == child.parent_thread_id
                    && other.group_id.as_deref() == Some(group)
                    && super::compare::is_person_compare(other)
            })
            .map(|other| other.id.clone())
            .collect();
    }
    let Some(own) = task(&child.id) else {
        return vec![];
    };
    threads
        .iter()
        .filter(|other| {
            other.id != child.id
                && !other.dormant()
                && other.parent_thread_id == child.parent_thread_id
                && other.group_id.as_deref() == Some(group)
        })
        .filter(|other| task(&other.id).as_deref() == Some(own.as_str()))
        .map(|other| other.id.clone())
        .collect()
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    real(a) == real(b)
}

/// Whether a merge is under way in `dir`.
pub(crate) fn merging(dir: &Path) -> bool {
    git::git(dir, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok_and(|head| !head.is_empty())
}

pub(super) fn resolve_branch_tip(dir: &Path, branch: &str) -> Result<String> {
    let local = format!("refs/heads/{branch}");
    git::git(dir, &["rev-parse", "-q", "--verify", &format!("{local}^{{commit}}")])
        .map_err(|_| format!("The branch {branch} is gone."))
}

pub(super) fn is_ancestor(dir: &Path, tip: &str, head: &str) -> bool {
    git::git(dir, &["merge-base", "--is-ancestor", tip, head]).is_ok()
}

/// Why a session is dormant (`archived` or `settled`), reusing [`ThreadSummary::dormant`].
pub(crate) fn dormant_word(summary: &ThreadSummary) -> Option<&'static str> {
    if summary.archived {
        Some("archived")
    } else if summary.dormant() {
        Some("settled")
    } else {
        None
    }
}

pub(super) fn plural_files(count: usize) -> &'static str {
    if count == 1 { "file" } else { "files" }
}

/// Verifies `dir` is a clean, non-detached, non-merging parent checkout on a branch other than `branch`, returning
/// `(into_branch, parent_head)`.
pub(super) fn check_parent_for_merge(dir: &Path, branch: &str) -> Result<(String, String)> {
    if !dir.exists() {
        return Err("The parent's folder is gone.".into());
    }
    let into = git::checked_out(dir).ok_or_else(|| {
        "The parent's folder has no branch checked out (a detached HEAD). Check one out, then merge.".to_string()
    })?;
    if into == branch {
        return Err(format!("The parent's folder has {branch} itself checked out."));
    }
    if merging(dir) {
        return Err("A merge is already under way in the parent's folder. Finish or abort it first.".into());
    }
    let parent_head = git::head_commit(dir).ok_or_else(|| "The parent branch has no commits yet.".to_string())?;
    let changed = git::tracked_changed_count(dir)?;
    if changed > 0 {
        return Err(format!(
            "The parent's folder has uncommitted changes in {changed} {}. Commit or stash them, then merge.",
            plural_files(changed)
        ));
    }
    Ok((into, parent_head))
}

/// The merge itself, on a blocking thread: the checks only git can answer, then `git merge --no-ff`.
fn merge_into(target: &Target) -> Result<MergeOutcome> {
    let lock = git::worktree_lock(&target.dir);
    let _one = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Target {
        dir,
        branch,
        child_dir,
        title,
    } = target;
    git::check_ref_arg("branch", branch)?;
    if let Some(child_dir) = child_dir.as_deref().filter(|dir| dir.exists()) {
        let left = git::uncommitted(child_dir)?;
        if left.files > 0 {
            return Err(format!(
                "\"{title}\" left work it did not commit ({} {}). Ask it to commit, then merge.",
                left.files,
                if left.files == 1 { "file" } else { "files" }
            ));
        }
    }
    let (into, parent_head) = check_parent_for_merge(dir, branch)?;
    let tip = resolve_branch_tip(dir, branch)?;
    if is_ancestor(dir, &tip, &parent_head) {
        return Ok(MergeOutcome::UpToDate {
            branch: branch.clone(),
            into,
        });
    }
    run_merge(dir, branch, &tip, into, &parent_head, title, || Ok(()))
}

/// Runs `git merge --no-ff` for `rev` into `dir`'s checked-out branch `into`, aborting cleanly on conflict.
pub(super) fn run_merge(
    dir: &Path,
    branch: &str,
    rev: &str,
    into: String,
    head: &str,
    title: &str,
    before_merge: impl FnOnce() -> Result<()>,
) -> Result<MergeOutcome> {
    let paths = git::merge_tree_conflicts(dir, head, rev)?;
    if !paths.is_empty() {
        return Ok(MergeOutcome::Conflict {
            branch: branch.to_owned(),
            into,
            paths,
        });
    }
    let index = git::checkout::Index::acquire(dir)?;
    let (current, tip) = check_parent_for_merge(dir, branch)?;
    if current != into || tip != head {
        return Err(STALE_PARENT_HEAD.into());
    }
    let env = [index.env()?];
    let message = merge_message(title, branch);
    before_merge()?;
    if let Err(error) = git::git_with(
        dir,
        &[
            "merge",
            "--no-ff",
            "--no-edit",
            "--no-overwrite-ignore",
            "-m",
            &message,
            rev,
        ],
        &env,
    ) {
        if merging(dir) {
            git::git_with(dir, &["merge", "--abort"], &env)
                .map_err(|e| format!("Could not abort the failed merge: {e}"))?;
        }
        return Err(format!("git refused the merge: {error}"));
    }
    index.publish()?;
    let commit = git::git(dir, &["rev-parse", "HEAD"])?;
    Ok(MergeOutcome::Merged {
        branch: branch.to_owned(),
        into,
        commit,
    })
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;
