//! Checked preview, keep, and undo for fan-out subsessions (`wb_subsession_merge_preview`,
//! `wb_subsession_keep_checked`, `wb_subsession_keep_undo`).
//!
//! Each mutating call holds `UpdateActivity`, serializes per parent on [`Workbench::keep_gate`], checks organization
//! scope on both sessions, holds [`Reverting`] across validation, git mutation, sibling archiving, and notice logging,
//! and rejects stale `(parent_head, child_head)` or unconsented uncommitted child files.

#[path = "merge_resolution.rs"]
mod resolution;
use resolution::Pending;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::super::results::ResultStatus;
use super::{
    MergeOutcome, Target, check_parent_for_merge, dormant_word, is_ancestor, merged_notice, merging, plural_files,
    resolve_branch_tip, run_merge, siblings,
};
use crate::event::{CompareKept, CompareUndone, NoticeKind, ThreadSummary};
use crate::store::ThreadRecord;
use crate::{Result, Reverting, UpdateActivity, Workbench, git};

/// Host feature advertised when checked keep, merge preview, and undo keep are available.
pub const CHECKED_KEEP_FEATURE: &str = "checked-subsession-keep";

/// Refusal when the parent branch moved after the caller previewed the merge.
pub const STALE_PARENT_HEAD: &str = "The parent branch changed since you previewed this merge. Refresh and try again.";

/// Refusal when the chosen attempt's branch moved after the caller previewed it.
pub const STALE_CHILD_HEAD: &str = "This subsession's branch changed since you previewed it. Refresh and try again.";

/// Whether `error` came from a stale-head check in [`Workbench::keep_subsession_checked`].
pub fn is_stale_head_error(error: &str) -> bool {
    error == STALE_PARENT_HEAD || error == STALE_CHILD_HEAD
}

/// Read-only merge preview for one subsession (`wb_subsession_merge_preview`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePreview {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_snapshot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_head: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_head: Option<String>,
    pub child_uncommitted: u32,
    pub parent_uncommitted: u32,
    pub status: MergePreviewStatus,
    /// First non-empty line of the child's settled last turn answer (or failure reason), when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// The `Tests:` line from the child's settled final message, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests: Option<String>,
    /// How the child's settled last turn ended, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_status: Option<ResultStatus>,
}

/// Outcome of a read-only merge preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MergePreviewStatus {
    Clean,
    UpToDate,
    #[serde(rename_all = "camelCase")]
    Conflict {
        paths: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    ChildUncommitted {
        files: u32,
    },
    #[serde(rename_all = "camelCase")]
    ParentDirty {
        files: u32,
    },
    ParentBusy,
    ChildBusy,
    #[serde(rename_all = "camelCase")]
    AlreadyKept {
        winner: String,
    },
    #[serde(rename_all = "camelCase")]
    Unavailable {
        reason: String,
    },
}

/// Reviewed-state preconditions for [`Workbench::keep_subsession_checked`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepCheckedArgs {
    pub expected_parent_branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_child_snapshot: Option<String>,
    pub expected_parent_head: String,
    pub expected_child_head: String,
    #[serde(default)]
    pub commit_uncommitted: bool,
}

/// A recorded choice or merge eligible for [`Workbench::undo_subsession_keep`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepUndo {
    pub child: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub before_head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<String>,
}

/// A sibling that could not be archived during keep or restored during undo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiblingError {
    pub thread_id: String,
    pub error: String,
}

/// Result of [`Workbench::keep_subsession_checked`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptChecked {
    pub merge: MergeOutcome,
    pub discarded: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discard_errors: Vec<SiblingError>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<KeepUndo>,
}

/// Exact merge identifiers required to undo a kept attempt ([`Workbench::undo_subsession_keep`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoKeepArgs {
    pub before_head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<String>,
}

/// Result of [`Workbench::undo_subsession_keep`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoneKeep {
    pub into: String,
    pub head: String,
    pub restored: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restore_errors: Vec<SiblingError>,
}

/// Active (not yet undone) [`CompareKept`] records replayed from a parent's ordered notice kinds.
pub fn active_compare_keeps(notices: impl IntoIterator<Item = NoticeKind>) -> Vec<CompareKept> {
    let mut active = Vec::new();
    for notice in notices {
        match notice {
            NoticeKind::CompareKept(kept) => active.push(kept),
            NoticeKind::CompareUndone(undone) => {
                if let Some(pos) = active.iter().rposition(|kept: &CompareKept| {
                    kept.child == undone.child
                        && kept.group == undone.group
                        && kept.before_head == undone.before_head
                        && kept.merge_commit == undone.merge_commit
                }) {
                    active.remove(pos);
                }
            }
            _ => {}
        }
    }
    active
}

fn preview_with(status: MergePreviewStatus) -> MergePreview {
    MergePreview {
        parent_branch: None,
        child_snapshot: None,
        parent_head: None,
        child_head: None,
        child_uncommitted: 0,
        parent_uncommitted: 0,
        status,
        summary: None,
        tests: None,
        result_status: None,
    }
}

fn first_summary_line(text: &str) -> Option<String> {
    const MAX_SUMMARY_CHARS: usize = 240;
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("Tests:"))?;
    let mut chars = line.chars();
    let prefix: String = chars.by_ref().take(MAX_SUMMARY_CHARS).collect();
    if chars.next().is_some() {
        Some(format!("{prefix}\u{2026}"))
    } else {
        Some(prefix)
    }
}

fn uncommitted_count(dir: &Path) -> Result<usize> {
    Ok(git::tracked_changed_count(dir)? + git::untracked_files(dir)?.len())
}

fn saturating_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl Workbench {
    fn scoped_record(&self, thread_id: &str) -> Result<ThreadRecord> {
        self.reader()
            .thread(thread_id)?
            .filter(|record| self.in_scope(&record.scope))
            .ok_or_else(|| format!("No session {thread_id}."))
    }

    fn session_busy(&self, id: &str) -> Result<bool> {
        let live_busy = self.live(id).is_some_and(|live| {
            let state = live.state();
            !state.turns.is_empty() || !state.background.is_empty()
        });
        Ok(live_busy || self.record(id)?.summary.status.busy())
    }

    fn ensure_parent_clear(&self, parent: &ThreadRecord) -> Result<()> {
        let id = &parent.summary.id;
        if self.session_busy(id)? {
            return Err("The parent's agent is still working. Wait for its turn to end, or stop it first.".into());
        }
        if self.side_chat_live(id) {
            return Err("Stop the agents of this session's side chats first: they work in the parent's folder.".into());
        }
        if parent.summary.worktree.is_none() && self.other_live_in_project_folder(id, &parent.summary.project_id)? {
            return Err("Another session's agent is working in the project's folder. Wait for its turn to end.".into());
        }
        Ok(())
    }

    pub(crate) fn parent_active_keeps(&self, parent_id: &str) -> Result<Vec<CompareKept>> {
        Ok(active_compare_keeps(self.reader().notice_kinds(parent_id)?))
    }

    fn active_keep_for(&self, parent_id: &str, child: &ThreadSummary) -> Result<Option<CompareKept>> {
        let active = self.parent_active_keeps(parent_id)?;
        let mut own_task: Option<Option<String>> = None;
        for kept in active.into_iter().rev() {
            if kept.child == child.id || kept.discarded.iter().any(|id| id == &child.id) {
                return Ok(Some(kept));
            }
            if child.group_id.is_some() && kept.group == child.group_id {
                if crate::linked::compare::is_person_compare(child) {
                    return Ok(Some(kept));
                }
                let own = own_task.get_or_insert_with(|| self.first_task(&child.id));
                if own.is_some() && self.first_task(&kept.child) == *own {
                    return Ok(Some(kept));
                }
            }
        }
        Ok(None)
    }

    /// Computes a read-only merge preview for `child_id` against its parent's checked-out branch.
    pub async fn preview_subsession_merge(&self, child_id: &str) -> Result<MergePreview> {
        let child = self.scoped_record(child_id)?;
        let parent_id = child
            .summary
            .parent_thread_id
            .clone()
            .ok_or_else(|| "This session is not a subsession.".to_string())?;
        let _ = self.scoped_record(&parent_id)?;
        if let Some(path) = self.journal(&parent_id)
            && path.try_exists().map_err(|e| e.to_string())?
        {
            let gate = self.keep_gate(&parent_id);
            let _keep = gate.lock().await;
            self.recover_keep(&parent_id).await?;
        }

        self.checkpoint_written(child_id).await;
        self.checkpoint_written(&parent_id).await;

        let child = self.scoped_record(child_id)?;
        let parent = self.scoped_record(&parent_id)?;
        let mut preview = self.compute_merge_preview(&child, &parent).await?;
        if let Ok(Some(result)) = self.settled_peer_result(child) {
            preview.summary = first_summary_line(&result.last_message);
            preview.tests = result.tests;
            preview.result_status = Some(result.status);
        }
        Ok(preview)
    }

    async fn compute_merge_preview(&self, child: &ThreadRecord, parent: &ThreadRecord) -> Result<MergePreview> {
        let child_id = &child.summary.id;
        let parent_id = &parent.summary.id;
        if let Some(state) = dormant_word(&parent.summary) {
            return Ok(preview_with(MergePreviewStatus::Unavailable {
                reason: format!("The parent session is {state}."),
            }));
        }
        if let Some(kept) = self.active_keep_for(parent_id, &child.summary)? {
            if kept.child == *child_id
                && let Some(state) = dormant_word(&child.summary)
            {
                return Ok(preview_with(MergePreviewStatus::Unavailable {
                    reason: format!("This subsession is {state}."),
                }));
            }
            let target = self.resolve_target(child, parent).ok();
            let winner = kept.child;
            let Some(target) = target else {
                return Ok(preview_with(MergePreviewStatus::AlreadyKept { winner }));
            };
            return nexus_task::spawn_blocking(move || preview_already_kept(&target, winner))
                .await
                .map_err(|error| error.to_string());
        }
        if let Some(state) = dormant_word(&child.summary) {
            return Ok(preview_with(MergePreviewStatus::Unavailable {
                reason: format!("This subsession is {state}."),
            }));
        }
        let parent_busy = self.is_reverting(parent_id)
            || self.session_busy(parent_id)?
            || self.side_chat_live(parent_id)
            || (parent.summary.worktree.is_none()
                && self.other_live_in_project_folder(parent_id, &parent.summary.project_id)?);
        if parent_busy {
            return Ok(preview_with(MergePreviewStatus::ParentBusy));
        }
        if self.is_reverting(child_id) || self.session_busy(child_id)? {
            return Ok(preview_with(MergePreviewStatus::ChildBusy));
        }
        let target = match self.resolve_target(child, parent) {
            Ok(target) => target,
            Err(reason) => return Ok(preview_with(MergePreviewStatus::Unavailable { reason })),
        };
        nexus_task::spawn_blocking(move || preview_git(&target))
            .await
            .map_err(|error| error.to_string())
    }

    /// Merges `child_id` into its parent only if the reviewed heads and safety guards still hold, stops and archives
    /// siblings of the same fan-out, and appends `NoticeKind::CompareKept` to the parent's log.
    pub async fn keep_subsession_checked(&self, child_id: &str, args: KeepCheckedArgs) -> Result<KeptChecked> {
        // Dropping a request must not release the gate while the blocking Git work still runs.
        let workbench = self.clone();
        let id = child_id.to_owned();
        nexus_task::spawn(async move { workbench.keep_subsession_checked_inner(&id, args).await })
            .await
            .map_err(|e| e.to_string())?
    }

    async fn keep_subsession_checked_inner(&self, child_id: &str, args: KeepCheckedArgs) -> Result<KeptChecked> {
        let _activity = UpdateActivity::begin(self)?;
        let child = self.scoped_record(child_id)?;
        let parent_id = child
            .summary
            .parent_thread_id
            .clone()
            .ok_or_else(|| "This session is not a subsession.".to_string())?;
        if parent_id == child_id {
            return Err("This session cannot be its own parent.".into());
        }
        let _ = self.scoped_record(&parent_id)?;

        let gate = self.keep_gate(&parent_id);
        let _keep = gate.lock().await;
        self.recover_keep(&parent_id).await?;

        self.checkpoint_written(child_id).await;
        self.checkpoint_written(&parent_id).await;
        let marked = if args.commit_uncommitted {
            self.inner.host.marks_commits().await
        } else {
            false
        };

        let _parent_hold = Reverting::hold(self, &parent_id)?;
        let _child_hold = Reverting::hold(self, child_id)?;

        self.checkpoint_written(child_id).await;
        self.checkpoint_written(&parent_id).await;

        let child = self.scoped_record(child_id)?;
        let parent = self.scoped_record(&parent_id)?;
        if let Some(state) = dormant_word(&child.summary) {
            return Err(format!("This subsession is {state}. Restore it before keeping it."));
        }
        if let Some(state) = dormant_word(&parent.summary) {
            return Err(format!(
                "The parent session is {state}. Restore it before keeping a subsession."
            ));
        }
        self.ensure_parent_clear(&parent)?;
        if self.session_busy(child_id)? {
            return Err(format!(
                "\"{}\" is still working. Wait for its turn to end, or stop it, then merge.",
                child.summary.title
            ));
        }
        if let Some(kept) = self.active_keep_for(&parent_id, &child.summary)? {
            if kept.child == child_id {
                return Err("This attempt is already kept.".into());
            }
            return Err(format!(
                "This comparison already kept another attempt ({}). Undo that keep first.",
                kept.child
            ));
        }
        let target = self.resolve_target(&child, &parent)?;
        let before_head = args.expected_parent_head.clone();
        let group = child.summary.group_id.clone();
        let mut pending = Pending {
            kept: CompareKept {
                child: child_id.to_owned(),
                group: group.clone(),
                before_head: before_head.clone(),
                branch: target.branch.clone(),
                into: args.expected_parent_branch.clone(),
                merge_commit: None,
                discarded: siblings(&self.threads()?, &child.summary, |id| self.first_task(id)),
            },
            undo: false,
            child_head: args.expected_child_head.clone(),
        };
        let journal = self.journal(&parent_id);
        let (merge, pending) = nexus_task::spawn_blocking(move || {
            let merge = merge_checked_into(&target, &args, marked, |tip| {
                pending.child_head = tip.to_owned();
                pending.save(journal.as_deref())
            })?;
            if let MergeOutcome::Merged { commit, .. } = &merge {
                pending.kept.merge_commit = Some(commit.clone());
                pending.save(journal.as_deref())?;
            }
            Ok::<_, String>((merge, pending))
        })
        .await
        .map_err(|error| error.to_string())??;
        if matches!(merge, MergeOutcome::Conflict { .. }) {
            resolution::clear(self.journal(&parent_id).as_deref())?;
            return Ok(KeptChecked {
                merge,
                discarded: vec![],
                discard_errors: vec![],
                undo: None,
            });
        }
        let merge_commit = pending.kept.merge_commit.clone();
        let (discarded, discard_errors) = self.finish_resolution(&parent_id, &child.summary.title, &pending)?;
        let undo = merge_commit.map(|merge_commit| KeepUndo {
            child: child_id.to_string(),
            group,
            before_head,
            merge_commit: Some(merge_commit),
        });
        Ok(KeptChecked {
            merge,
            discarded,
            discard_errors,
            undo,
        })
    }

    /// Reverts the parent's merge commit back to `args.before_head` when `HEAD` still equals `args.merge_commit` and
    /// the parent has no tracked uncommitted edits, then restores discarded siblings.
    pub async fn undo_subsession_keep(&self, child_id: &str, args: UndoKeepArgs) -> Result<UndoneKeep> {
        // Dropping a request must not release the gate while the blocking Git work still runs.
        let workbench = self.clone();
        let id = child_id.to_owned();
        nexus_task::spawn(async move { workbench.undo_subsession_keep_inner(&id, args).await })
            .await
            .map_err(|e| e.to_string())?
    }

    async fn undo_subsession_keep_inner(&self, child_id: &str, args: UndoKeepArgs) -> Result<UndoneKeep> {
        let _activity = UpdateActivity::begin(self)?;
        let child = self.scoped_record(child_id)?;
        let parent_id = child
            .summary
            .parent_thread_id
            .clone()
            .ok_or_else(|| "This session is not a subsession.".to_string())?;
        let _ = self.scoped_record(&parent_id)?;

        let gate = self.keep_gate(&parent_id);
        let _keep = gate.lock().await;
        self.recover_keep(&parent_id).await?;

        self.checkpoint_written(&parent_id).await;
        let _parent_hold = Reverting::hold(self, &parent_id)?;
        let _child_hold = Reverting::hold(self, child_id)?;
        self.checkpoint_written(&parent_id).await;

        let child = self.scoped_record(child_id)?;
        let parent = self.scoped_record(&parent_id)?;
        if let Some(state) = dormant_word(&parent.summary) {
            return Err(format!("The parent session is {state}. Restore it before undoing."));
        }
        self.ensure_parent_clear(&parent)?;

        if let Some(state) = dormant_word(&child.summary) {
            return Err(format!("This subsession is {state}. Restore it before undoing."));
        }
        let kept = self
            .parent_active_keeps(&parent_id)?
            .into_iter()
            .rev()
            .find(|kept| {
                kept.child == child_id && kept.before_head == args.before_head && kept.merge_commit == args.merge_commit
            })
            .ok_or_else(|| "There is no active kept merge matching this subsession.".to_string())?;

        let into = kept.into.clone();
        let pending = Pending {
            kept,
            undo: true,
            child_head: String::new(),
        };
        let head = if let Some(merge_commit) = args.merge_commit {
            let target = self.resolve_target(&child, &parent)?;
            let expected_into = into.clone();
            let before_head = args.before_head.clone();
            let journal = self.journal(&parent_id);
            let intent = pending.clone();
            nexus_task::spawn_blocking(move || {
                reset_merge_in(&target.dir, &expected_into, &before_head, &merge_commit, || {
                    intent.save(journal.as_deref())
                })
            })
            .await
            .map_err(|error| error.to_string())??;
            args.before_head
        } else {
            // Up-to-date keeps only resolved the comparison. Leave the checkout alone.
            let target = self.resolve_target(&child, &parent)?;
            let target_branch = into.clone();
            nexus_task::spawn_blocking(move || resolve_branch_tip(&target.dir, &target_branch))
                .await
                .map_err(|e| e.to_string())??
        };
        let (restored, restore_errors) = self.finish_resolution(&parent_id, &child.summary.title, &pending)?;
        Ok(UndoneKeep {
            into,
            head,
            restored,
            restore_errors,
        })
    }
}

fn preview_already_kept(target: &Target, winner: String) -> MergePreview {
    if !target.dir.exists() {
        return preview_with(MergePreviewStatus::AlreadyKept { winner });
    }
    let parent_head = git::head_commit(&target.dir);
    let child_head = git::check_ref_arg("branch", &target.branch)
        .ok()
        .and_then(|()| resolve_branch_tip(&target.dir, &target.branch).ok());
    let parent_uncommitted = if parent_head.is_some() {
        saturating_u32(git::tracked_changed_count(&target.dir).unwrap_or(0))
    } else {
        0
    };
    MergePreview {
        parent_branch: git::checked_out(&target.dir),
        parent_head,
        child_head,
        parent_uncommitted,
        ..preview_with(MergePreviewStatus::AlreadyKept { winner })
    }
}

fn preview_git(target: &Target) -> MergePreview {
    if !target.dir.exists() {
        return preview_with(MergePreviewStatus::Unavailable {
            reason: "The parent's folder is gone.".into(),
        });
    }
    let parent_head = git::head_commit(&target.dir);
    let Some(into) = git::checked_out(&target.dir) else {
        return MergePreview {
            parent_head,
            ..preview_with(MergePreviewStatus::Unavailable {
                reason: "The parent's folder has no branch checked out (a detached HEAD).".into(),
            })
        };
    };
    let Some(parent_head) = parent_head else {
        return preview_with(MergePreviewStatus::Unavailable {
            reason: "The parent branch has no commits yet.".into(),
        });
    };
    if into == target.branch {
        return MergePreview {
            parent_head: Some(parent_head),
            ..preview_with(MergePreviewStatus::Unavailable {
                reason: format!("The parent's folder has {} itself checked out.", target.branch),
            })
        };
    }
    if merging(&target.dir) {
        return MergePreview {
            parent_head: Some(parent_head),
            ..preview_with(MergePreviewStatus::Unavailable {
                reason: "A merge is already under way in the parent's folder.".into(),
            })
        };
    }
    if let Err(reason) = git::check_ref_arg("branch", &target.branch) {
        return MergePreview {
            parent_head: Some(parent_head),
            ..preview_with(MergePreviewStatus::Unavailable { reason })
        };
    }
    let child_head = match resolve_branch_tip(&target.dir, &target.branch) {
        Ok(tip) => tip,
        Err(reason) => {
            return MergePreview {
                parent_head: Some(parent_head),
                ..preview_with(MergePreviewStatus::Unavailable { reason })
            };
        }
    };
    let parent_uncommitted = match git::tracked_changed_count(&target.dir) {
        Ok(count) => saturating_u32(count),
        Err(reason) => {
            return MergePreview {
                parent_head: Some(parent_head),
                child_head: Some(child_head),
                ..preview_with(MergePreviewStatus::Unavailable { reason })
            };
        }
    };
    let child_uncommitted = match target.child_dir.as_deref().filter(|dir| dir.exists()) {
        Some(child_dir) => match uncommitted_count(child_dir) {
            Ok(count) => saturating_u32(count),
            Err(reason) => {
                return MergePreview {
                    parent_head: Some(parent_head),
                    child_head: Some(child_head),
                    parent_uncommitted,
                    ..preview_with(MergePreviewStatus::Unavailable { reason })
                };
            }
        },
        None => 0,
    };
    let child_snapshot = if child_uncommitted > 0 {
        match target.child_dir.as_deref().map(git::checkout::snapshot).transpose() {
            Ok(snapshot) => snapshot,
            Err(reason) => return preview_with(MergePreviewStatus::Unavailable { reason }),
        }
    } else {
        None
    };
    let status = if parent_uncommitted > 0 {
        MergePreviewStatus::ParentDirty {
            files: parent_uncommitted,
        }
    } else if child_uncommitted > 0 {
        MergePreviewStatus::ChildUncommitted {
            files: child_uncommitted,
        }
    } else if is_ancestor(&target.dir, &child_head, &parent_head) {
        MergePreviewStatus::UpToDate
    } else {
        match git::merge_tree_conflicts(&target.dir, &parent_head, &child_head) {
            Ok(paths) if paths.is_empty() => MergePreviewStatus::Clean,
            Ok(paths) => MergePreviewStatus::Conflict { paths },
            Err(reason) => MergePreviewStatus::Unavailable { reason },
        }
    };
    MergePreview {
        parent_branch: Some(into),
        child_snapshot,
        parent_head: Some(parent_head),
        child_head: Some(child_head),
        child_uncommitted,
        parent_uncommitted,
        ..preview_with(status)
    }
}

fn merge_checked_into(
    target: &Target,
    args: &KeepCheckedArgs,
    marked: bool,
    before_merge: impl FnOnce(&str) -> Result<()>,
) -> Result<MergeOutcome> {
    let lock = git::worktree_lock(&target.dir);
    let _one = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Target {
        dir,
        branch,
        child_dir,
        title,
    } = target;
    git::check_ref_arg("branch", branch)?;
    let (into, parent_head) = check_parent_for_merge(dir, branch)?;
    let mut child_head = resolve_branch_tip(dir, branch)?;
    if parent_head != args.expected_parent_head || into != args.expected_parent_branch {
        return Err(STALE_PARENT_HEAD.into());
    }
    if child_head != args.expected_child_head {
        return Err(STALE_CHILD_HEAD.into());
    }
    let child_dir = child_dir.as_deref().filter(|dir| dir.exists());
    let left = child_dir.map(uncommitted_count).transpose()?.unwrap_or(0);
    if left > 0 && !args.commit_uncommitted {
        return Err(format!(
            "\"{title}\" left work it did not commit ({left} {}). Commit those changes first, then merge.",
            plural_files(left)
        ));
    }
    if args.commit_uncommitted && (left > 0 || args.expected_child_snapshot.is_some()) {
        let snapshot = args.expected_child_snapshot.as_deref().ok_or(STALE_CHILD_HEAD)?;
        let message = format!("Save uncommitted changes from \"{title}\" ({branch})");
        child_head = git::checkout::commit_reviewed(
            child_dir.ok_or(STALE_CHILD_HEAD)?,
            branch,
            &child_head,
            snapshot,
            &message,
            marked,
        )?;
    }
    if is_ancestor(dir, &child_head, &parent_head) {
        return Ok(MergeOutcome::UpToDate {
            branch: branch.clone(),
            into,
        });
    }
    run_merge(dir, branch, &child_head, into, &parent_head, title, || {
        before_merge(&child_head)
    })
}

fn reset_merge_in(
    dir: &Path,
    expected_into: &str,
    before_head: &str,
    merge_commit: &str,
    before_write: impl FnOnce() -> Result<()>,
) -> Result<String> {
    let lock = git::worktree_lock(dir);
    let _one = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !dir.exists() {
        return Err("The parent's folder is gone.".into());
    }
    let into = git::checked_out(dir)
        .ok_or_else(|| "The parent's folder has no branch checked out (a detached HEAD).".to_string())?;
    if into != expected_into {
        return Err(format!(
            "The parent's folder is now on {into}, not {expected_into}. Switch back before undoing."
        ));
    }
    if merging(dir) {
        return Err("A merge is already under way in the parent's folder. Finish or abort it first.".into());
    }
    let head = git::head_commit(dir).ok_or_else(|| "The parent branch has no commits.".to_string())?;
    if head != merge_commit {
        return Err("The parent branch moved past the merge commit, so Undo cannot reset it safely.".into());
    }
    let first_parent = git::git(dir, &["rev-parse", "-q", "--verify", "HEAD^1^{commit}"])
        .map_err(|_| "Could not read the merge commit's first parent.".to_string())?;
    if first_parent != before_head {
        return Err("The merge commit's first parent does not match the recorded commit.".into());
    }
    let changed = git::tracked_changed_count(dir)?;
    if changed > 0 {
        return Err(format!(
            "The parent's folder has uncommitted changes in {changed} {}. Commit or stash them before undoing.",
            plural_files(changed)
        ));
    }
    git::checkout::undo(dir, expected_into, merge_commit, before_head, before_write)
        .map_err(|error| format!("git refused to undo the merge: {error}"))?;
    Ok(into)
}
