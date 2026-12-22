//! The compare card's rules, with no UI: which subsessions make one fan-out, where its card sits, what its header and
//! each attempt's lines say, merge-readiness badges, keep/undo gating, and which actions each attempt offers.
//! The view is `compare_card.rs`.

use std::collections::HashMap;

use nexus_desktop_models::code_blocks::{Block, CompareResolution};
use nexus_workbench::branch_changes::DiffStat;
use nexus_workbench::event::{CompareKept, NoticeKind, SessionAgent, ThreadStatus, ThreadSummary};
use nexus_workbench::linked::compare::GROUP_PREFIX;
use nexus_workbench::linked::merge::{KeepUndo, MergePreview, MergePreviewStatus, active_compare_keeps};
use nexus_workbench::linked::results::ResultStatus;
use nexus_workbench::session_results::ReadResult;

use crate::ui::format;
use crate::workspace::compare_picker::PreviewLoad;

/// Tooltip shown when a remote host predates `checked-subsession-keep`.
pub const UPDATE_HOST_TO_KEEP: &str = "Update this host to keep a comparison safely.";

/// Where an attempt is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttemptState {
    Running,
    NeedsYou,
    Done,
    /// `wb_subsession_keep_checked` is currently running for this attempt.
    Keeping,
    /// Merged and kept as the comparison winner (unless later undone).
    Kept,
    Failed,
    Stopped,
    /// Archived: discarded, by "Keep this one" on a sibling or by hand.
    Discarded,
    Settled,
}

/// What a row offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptAction {
    /// Merge it into the parent and discard the others.
    Keep,
    /// Its branch against its base, in the Changes view.
    Diff,
    /// Open the subsession.
    Open,
}

/// Visual tone for a merge-readiness label (monochrome by default; hue only for warning/conflict).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Muted,
    Warning,
    Danger,
}

/// Compact merge-readiness label rendered beside an attempt's stat line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadinessBadge {
    pub text: String,
    pub tone: BadgeTone,
}

/// Whether the `Kept` row offers `Undo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoState {
    Hidden,
    Available(KeepUndo),
    Blocked { reason: String },
}

/// One subsession of a fan-out, as its row shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    pub id: String,
    pub title: String,
    pub agent: SessionAgent,
    pub model: Option<String>,
    pub effort: Option<nexus_workbench::event::Effort>,
    pub state: AttemptState,
    /// It works in a worktree on a branch of its own: there is something to merge and diff.
    pub branch: Option<String>,
    /// What its branch changed, as its last turn left it.
    pub stat: Option<DiffStat>,
    /// The first line of its last result.
    pub summary: Option<String>,
    /// Its Tests line, as it wrote it.
    pub tests: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub cost_usd: f64,
    pub plan_billed: bool,
}

/// The subsessions of one fan-out (one `group_id`, one prompt), oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct FanOut {
    pub group: String,
    pub prompt_title: Option<String>,
    /// True when every session sharing `group` belongs to this single card (safe for `Discard all`).
    pub is_single_task: bool,
    pub attempts: Vec<Attempt>,
}

/// Where a `start_session` row sits among a fan-out: the first attempt's row is the card, the others' fold into it.
#[derive(Debug, Clone, PartialEq)]
pub enum CompareSlot {
    Card(FanOut),
    Folded,
}

/// An attempt's state: archived is discarded; else its status, and once idle its last result's ending.
pub fn state_of(session: &ThreadSummary, result: Option<&ReadResult>) -> AttemptState {
    if session.archived {
        return AttemptState::Discarded;
    }
    if session.dormant() {
        return AttemptState::Settled;
    }
    match session.status {
        ThreadStatus::Running | ThreadStatus::Starting => AttemptState::Running,
        ThreadStatus::Approval => AttemptState::NeedsYou,
        ThreadStatus::Error => AttemptState::Failed,
        ThreadStatus::Interrupted => AttemptState::Stopped,
        ThreadStatus::Idle => match result.map(|result| result.status) {
            Some(ResultStatus::Failed) => AttemptState::Failed,
            Some(ResultStatus::Stopped) => AttemptState::Stopped,
            Some(ResultStatus::Stalled) => AttemptState::NeedsYou,
            Some(ResultStatus::Waiting) => AttemptState::Running,
            _ => AttemptState::Done,
        },
    }
}

/// The task a `start_session` call's `input` gave its subsession: its prompt, trimmed. None when it has none.
pub fn prompt_of(input: &serde_json::Value) -> Option<&str> {
    input
        .get("prompt")?
        .as_str()
        .map(str::trim)
        .filter(|prompt| !prompt.is_empty())
}

fn attempt_of(session: &ThreadSummary, results: &HashMap<String, ReadResult>) -> Attempt {
    let result = results.get(&session.id);
    let worktree = session.worktree.as_ref().filter(|worktree| worktree.review.is_none());
    Attempt {
        id: session.id.clone(),
        title: session.title.clone(),
        agent: session.agent,
        model: session.model.clone(),
        effort: session.effort,
        state: state_of(session, result),
        branch: worktree.map(|worktree| worktree.branch.clone()),
        stat: worktree
            .and_then(|worktree| worktree.changes.as_ref())
            .map(|changes| changes.stat()),
        summary: result.and_then(|result| first_line(&result.text)),
        tests: result.and_then(|result| result.tests.clone()),
        created_at: session.created_at,
        updated_at: session.updated_at,
        cost_usd: session.cost_usd,
        plan_billed: nexus_workbench::event::plan_billed(session.agent, session.via, session.provider.is_some()),
    }
}

/// Builds a [`FanOut`] for a person-started comparison anchored by `Block::Compare`.
pub fn fan_out_from_started(
    started: &nexus_workbench::event::CompareStarted,
    sessions: &[&ThreadSummary],
    results: &HashMap<String, ReadResult>,
) -> FanOut {
    let by_id: HashMap<&str, &ThreadSummary> = sessions.iter().map(|s| (s.id.as_str(), *s)).collect();
    let successors: HashMap<&str, &ThreadSummary> = sessions
        .iter()
        .copied()
        .filter(|s| s.group_id.as_deref() == Some(&started.group))
        .filter_map(|s| Some((s.handoff_from.as_ref()?.thread_id.as_str(), s)))
        .collect();
    let mut attempts: Vec<Attempt> = started
        .attempts
        .iter()
        .filter_map(|id| {
            let mut id = id.as_str();
            // Bound the walk even if a host sends a cycle.
            for _ in 0..successors.len() {
                let Some(next) = successors.get(id) else { break };
                id = &next.id;
            }
            by_id.get(id).map(|s| attempt_of(s, results))
        })
        .collect();
    if attempts.is_empty() {
        let mut by_group: Vec<&ThreadSummary> = sessions
            .iter()
            .copied()
            .filter(|s| s.group_id.as_deref() == Some(started.group.as_str()))
            .collect();
        by_group.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
        attempts = by_group.into_iter().map(|s| attempt_of(s, results)).collect();
    }
    let prompt_title = started
        .prompt
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string);
    FanOut {
        group: started.group.clone(),
        prompt_title,
        is_single_task: true,
        attempts,
    }
}

/// The fan-out subsession `child` belongs to, among `sessions`: its siblings under `parent` with its `group_id` and
/// prompt. None when it has no group, its prompt is unknown, or fewer than two share both.
pub fn fan_out_of(
    parent: &str,
    child: &str,
    sessions: &[&ThreadSummary],
    results: &HashMap<String, ReadResult>,
    prompt: impl Fn(&str) -> Option<String>,
) -> Option<FanOut> {
    let group = sessions
        .iter()
        .find(|session| session.id == child && session.parent_thread_id.as_deref() == Some(parent))?
        .group_id
        .clone()?;
    let in_group: Vec<&ThreadSummary> = sessions
        .iter()
        .copied()
        .filter(|session| {
            session.parent_thread_id.as_deref() == Some(parent) && session.group_id.as_deref() == Some(group.as_str())
        })
        .collect();
    if in_group.len() < 2 {
        return None;
    }
    let total_in_group = in_group.len();
    let task = prompt(child)?;
    let mut members: Vec<&ThreadSummary> = in_group
        .into_iter()
        .filter(|session| session.id == child || prompt(&session.id).as_deref() == Some(task.as_str()))
        .collect();
    if members.len() < 2 {
        return None;
    }
    let is_single_task = members.len() == total_in_group;
    members.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
    let attempts = members
        .into_iter()
        .map(|session| attempt_of(session, results))
        .collect();
    Some(FanOut {
        group,
        prompt_title: None,
        is_single_task,
        attempts,
    })
}

/// Replays active (not yet undone) [`CompareKept`] notices from a transcript's blocks.
pub fn active_keeps_from_blocks(blocks: &[Block]) -> Vec<CompareKept> {
    active_compare_keeps(blocks.iter().filter_map(|block| match block.inner() {
        Block::CompareResolution { event, .. } => Some(match event.as_ref() {
            CompareResolution::Kept(kept) => NoticeKind::CompareKept(kept.clone()),
            CompareResolution::Undone(undone) => NoticeKind::CompareUndone(undone.clone()),
        }),
        _ => None,
    }))
}

/// Returns the active [`CompareKept`] winner belonging to `fan_out`, if any.
pub fn matching_active_keep<'a>(fan_out: &FanOut, active: &'a [CompareKept]) -> Option<&'a CompareKept> {
    active.iter().rev().find(|kept| {
        fan_out.attempts.iter().any(|attempt| attempt.id == kept.child)
            || (fan_out.group.starts_with(GROUP_PREFIX) && kept.group.as_deref() == Some(fan_out.group.as_str()))
    })
}

/// Fills missing summary, `Tests:` line, and settled result status from cached merge previews (used by quiet
/// person-started comparisons whose attempts do not send result frames to the parent transcript).
pub fn apply_preview_results<'a>(fan_out: &mut FanOut, preview_of: impl Fn(&str) -> Option<&'a PreviewLoad>) {
    for attempt in &mut fan_out.attempts {
        let Some(PreviewLoad::Ready(preview)) = preview_of(&attempt.id) else {
            continue;
        };
        if attempt.summary.is_none() {
            attempt.summary = preview.summary.clone();
        }
        if attempt.tests.is_none() {
            attempt.tests = preview.tests.clone();
        }
        if attempt.state == AttemptState::Done {
            match preview.result_status {
                Some(ResultStatus::Failed) => attempt.state = AttemptState::Failed,
                Some(ResultStatus::Stopped) => attempt.state = AttemptState::Stopped,
                Some(ResultStatus::Stalled) => attempt.state = AttemptState::NeedsYou,
                Some(ResultStatus::Waiting) => attempt.state = AttemptState::Running,
                _ => {}
            }
        }
    }
}

/// Applies in-flight `Keeping` and persisted `Kept` winner states onto `fan_out`.
pub fn apply_runtime_state(fan_out: &mut FanOut, keeping_child: Option<&str>, active_keep: Option<&CompareKept>) {
    for attempt in &mut fan_out.attempts {
        if matches!(attempt.state, AttemptState::Discarded | AttemptState::Settled) {
            continue;
        }
        if keeping_child == Some(attempt.id.as_str()) {
            attempt.state = AttemptState::Keeping;
        } else if active_keep.is_some_and(|kept| kept.child == attempt.id) {
            attempt.state = AttemptState::Kept;
        }
    }
}

/// Compact merge-readiness badge for a `Done` attempt.
pub fn preview_badge(load: Option<&PreviewLoad>) -> Option<ReadinessBadge> {
    match load? {
        PreviewLoad::Loading => Some(ReadinessBadge {
            text: "Checking merge…".into(),
            tone: BadgeTone::Muted,
        }),
        PreviewLoad::Failed(_) => Some(ReadinessBadge {
            text: "Merge check failed".into(),
            tone: BadgeTone::Warning,
        }),
        PreviewLoad::Ready(preview) => match &preview.status {
            MergePreviewStatus::Clean => Some(ReadinessBadge {
                text: "Merges cleanly".into(),
                tone: BadgeTone::Muted,
            }),
            MergePreviewStatus::UpToDate => Some(ReadinessBadge {
                text: "Already merged".into(),
                tone: BadgeTone::Muted,
            }),
            MergePreviewStatus::Conflict { paths } => Some(ReadinessBadge {
                text: format!("Conflicts in {} {}", paths.len(), plural_files(paths.len())),
                tone: BadgeTone::Danger,
            }),
            MergePreviewStatus::ChildUncommitted { files } => Some(ReadinessBadge {
                text: format!("{files} uncommitted {}", plural_files(*files as usize)),
                tone: BadgeTone::Warning,
            }),
            MergePreviewStatus::ParentDirty { .. } => Some(ReadinessBadge {
                text: "Parent has uncommitted edits".into(),
                tone: BadgeTone::Warning,
            }),
            MergePreviewStatus::ParentBusy => Some(ReadinessBadge {
                text: "Parent is busy".into(),
                tone: BadgeTone::Muted,
            }),
            MergePreviewStatus::ChildBusy => Some(ReadinessBadge {
                text: "Still working".into(),
                tone: BadgeTone::Muted,
            }),
            MergePreviewStatus::AlreadyKept { .. } => None,
            MergePreviewStatus::Unavailable { .. } => Some(ReadinessBadge {
                text: "Merge unavailable".into(),
                tone: BadgeTone::Warning,
            }),
        },
    }
}

/// Why `Keep this one` is disabled, or `None` when clicking it is allowed (including opening the inline commit prompt
/// for `ChildUncommitted`).
pub fn keep_block_reason(host_supported: bool, group_keeping: bool, load: Option<&PreviewLoad>) -> Option<String> {
    if !host_supported {
        return Some(UPDATE_HOST_TO_KEEP.into());
    }
    if group_keeping {
        return Some("A merge is already in progress.".into());
    }
    match load {
        None | Some(PreviewLoad::Loading) => Some("Checking merge readiness…".into()),
        Some(PreviewLoad::Failed(reason)) => Some(reason.clone()),
        Some(PreviewLoad::Ready(preview))
            if matches!(
                preview.status,
                MergePreviewStatus::Clean | MergePreviewStatus::UpToDate | MergePreviewStatus::ChildUncommitted { .. }
            ) && (preview.parent_branch.is_none()
                || (preview.child_uncommitted > 0 && preview.child_snapshot.is_none())) =>
        {
            Some(UPDATE_HOST_TO_KEEP.into())
        }
        Some(PreviewLoad::Ready(preview)) => match &preview.status {
            MergePreviewStatus::Clean | MergePreviewStatus::UpToDate | MergePreviewStatus::ChildUncommitted { .. } => {
                None
            }
            MergePreviewStatus::Conflict { paths } => Some(format!("Resolve conflicts in {}.", paths.join(", "))),
            MergePreviewStatus::ParentDirty { .. } => {
                Some("Commit or stash uncommitted edits in the parent first.".into())
            }
            MergePreviewStatus::ParentBusy => Some("Wait for the parent session to finish first.".into()),
            MergePreviewStatus::ChildBusy => Some("Wait for this attempt to finish first.".into()),
            MergePreviewStatus::AlreadyKept { .. } => Some("Another attempt is already kept.".into()),
            MergePreviewStatus::Unavailable { reason } => Some(reason.clone()),
        },
    }
}

/// Uncommitted file count when `load` is `ChildUncommitted { files }`.
pub fn uncommitted_files(load: Option<&PreviewLoad>) -> Option<u32> {
    match load {
        Some(PreviewLoad::Ready(MergePreview {
            status: MergePreviewStatus::ChildUncommitted { files },
            ..
        })) => Some(*files),
        _ => None,
    }
}

/// Whether `Undo` is shown on a `Kept` winner row, based on its recorded `merge_commit` and latest preview.
pub fn undo_state(kept: &CompareKept, load: Option<&PreviewLoad>, undoing: bool) -> UndoState {
    let Some(PreviewLoad::Ready(preview)) = load else {
        return UndoState::Hidden;
    };
    if !matches!(&preview.status, MergePreviewStatus::AlreadyKept { winner } if *winner == kept.child)
        || (kept.merge_commit.is_some()
            && (preview.parent_head != kept.merge_commit || preview.parent_branch.as_ref() != Some(&kept.into)))
    {
        return UndoState::Hidden;
    }
    if undoing {
        return UndoState::Blocked {
            reason: "Undoing merge…".into(),
        };
    }
    if kept.merge_commit.is_some() && preview.parent_uncommitted > 0 {
        return UndoState::Blocked {
            reason: "Commit or stash uncommitted edits on the parent branch before undoing.".into(),
        };
    }
    UndoState::Available(KeepUndo {
        child: kept.child.clone(),
        group: kept.group.clone(),
        before_head: kept.before_head.clone(),
        merge_commit: kept.merge_commit.clone(),
    })
}

/// Where a `start_session` row sits among a fan-out: the first attempt's row is the card, the others' fold into it
/// for the others, and None (its own row) outside a fan-out.
pub fn slot(fan_out: Option<FanOut>, child: &str) -> Option<CompareSlot> {
    let fan_out = fan_out?;
    Some(if fan_out.attempts.first().is_some_and(|first| first.id == child) {
        CompareSlot::Card(fan_out)
    } else {
        CompareSlot::Folded
    })
}

/// Inline confirmation label for `ChildUncommitted`.
pub fn commit_prompt_text(files: u32) -> String {
    format!("Commit {files} uncommitted {} and merge?", plural_files(files as usize))
}

fn plural_files(count: usize) -> &'static str {
    if count == 1 { "file" } else { "files" }
}

fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("Tests:"))
        .map(str::to_string)
}

impl FanOut {
    /// What the attempts were for: the first one's title, else the prompt line from `CompareStarted`.
    pub fn title(&self) -> &str {
        self.attempts
            .first()
            .map(|attempt| attempt.title.as_str())
            .filter(|title| !title.is_empty())
            .or(self.prompt_title.as_deref())
            .unwrap_or("")
    }

    /// The header: "Fix flaky checkout test · 3 attempts · 2 done", with "· 1 failed" when any failed.
    pub fn header(&self) -> String {
        let count = |state: AttemptState| self.attempts.iter().filter(|attempt| attempt.state == state).count();
        let done = count(AttemptState::Done) + count(AttemptState::Kept);
        let mut header = format!("{} · {} attempts · {done} done", self.title(), self.attempts.len());
        let failed = count(AttemptState::Failed);
        if failed > 0 {
            header.push_str(&format!(" · {failed} failed"));
        }
        header
    }

    /// The attempts "Stop all" stops: those still working or waiting on the person.
    pub fn stoppable(&self) -> Vec<String> {
        self.attempts
            .iter()
            .filter(|attempt| matches!(attempt.state, AttemptState::Running | AttemptState::NeedsYou))
            .map(|attempt| attempt.id.clone())
            .collect()
    }

    pub fn has_keeping(&self) -> bool {
        self.attempts
            .iter()
            .any(|attempt| attempt.state == AttemptState::Keeping)
    }

    pub fn has_kept(&self) -> bool {
        self.attempts.iter().any(|attempt| attempt.state == AttemptState::Kept)
    }

    pub fn can_discard_all(&self, host_supported: bool, discarding: bool) -> bool {
        host_supported
            && self.is_single_task
            && !discarding
            && !self.has_keeping()
            && !self.has_kept()
            && !self.attempts.iter().any(|a| a.state == AttemptState::Settled)
            && self
                .attempts
                .iter()
                .any(|attempt| attempt.state != AttemptState::Discarded)
    }
}

impl Attempt {
    pub fn live_status(&self, now: i64, retry: impl FnOnce() -> Option<nexus_desktop_sessions::runs::Retry>) -> String {
        if self.state != AttemptState::Running || self.agent != SessionAgent::Codex {
            return self.state_word(now);
        }
        let Some(wait) = retry() else {
            return self.state_word(now);
        };
        let label = if wait.overloaded {
            "Model overloaded · Retrying"
        } else {
            "Retrying"
        };
        let Some(deadline) = wait.deadline_ms.filter(|at| *at > now) else {
            return label.into();
        };
        let seconds = (deadline.saturating_sub(now) as u64).div_ceil(1000);
        if seconds < 60 {
            format!("{label} in {seconds}s")
        } else {
            format!("{label} in {}m {}s", seconds / 60, seconds % 60)
        }
    }

    /// What its row offers: running opens; finished rows always keep `Open ↗` beside `Keep`/`Diff`; discarded offers
    /// nothing.
    pub fn actions(&self) -> Vec<AttemptAction> {
        match self.state {
            AttemptState::Running | AttemptState::NeedsYou => vec![AttemptAction::Open],
            AttemptState::Discarded | AttemptState::Settled => vec![],
            AttemptState::Done if self.branch.is_some() => {
                vec![AttemptAction::Keep, AttemptAction::Diff, AttemptAction::Open]
            }
            AttemptState::Keeping => {
                if self.branch.is_some() {
                    vec![AttemptAction::Keep, AttemptAction::Diff, AttemptAction::Open]
                } else {
                    vec![AttemptAction::Open]
                }
            }
            AttemptState::Done | AttemptState::Kept | AttemptState::Failed | AttemptState::Stopped => {
                match self.branch {
                    Some(_) => vec![AttemptAction::Diff, AttemptAction::Open],
                    None => vec![AttemptAction::Open],
                }
            }
        }
    }

    /// Its state word after its agent and model.
    pub fn state_word(&self, now_ms: i64) -> String {
        match self.state {
            AttemptState::Running => format!("running · {}", crate::code::age(self.created_at, now_ms)),
            AttemptState::NeedsYou => "Needs you".into(),
            AttemptState::Done => String::new(),
            AttemptState::Keeping => "Keeping…".into(),
            AttemptState::Kept => "Kept".into(),
            AttemptState::Failed => "Failed".into(),
            AttemptState::Stopped => "Stopped".into(),
            AttemptState::Discarded => "Discarded".into(),
            AttemptState::Settled => "Settled".into(),
        }
    }

    /// Its numbers: "+14 −3 · 1 file · Tests: … · 42.0 s · $0.08" once finished (cost hidden when plan-billed).
    pub fn stat_line(&self) -> Option<String> {
        let active = matches!(self.state, AttemptState::Running | AttemptState::NeedsYou);
        let mut parts = Vec::new();
        if let Some(stat) = self.stat {
            let lines = format!("+{} −{}", stat.added, stat.removed);
            if active {
                parts.push(format!("{lines} so far"));
            } else {
                parts.push(format!(
                    "{lines} · {} {}",
                    stat.files,
                    plural_files(stat.files as usize)
                ));
            }
        }
        if !active && let Some(tests) = &self.tests {
            parts.push(tests.clone());
        }
        if !active && self.updated_at > self.created_at {
            parts.push(format::duration_precise((self.updated_at - self.created_at) as u64));
        }
        if !active && !self.plan_billed && self.cost_usd > 0.0 {
            parts.push(format::usd(self.cost_usd));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
