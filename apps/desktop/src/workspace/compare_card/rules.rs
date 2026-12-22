//! The compare card's rules, with no UI: which subsessions make one fan-out, where its card sits, what its header and
//! each attempt's lines say, and which actions each attempt offers. The view is `compare_card.rs`.
//!
//! Product decision (flagged by the lead, board P4): the canon has no compare card in the transcript. It is built from
//! the canon's transcript group card over sub-agents (canon_transcript.py `agents`: a header line with Stop all, then a
//! row per agent) and the Workbench's comparison group (canon_workbench_more.py `compare_group`: mark, agent, model,
//! a diff line, Open session and Pick this one). The spec's words win where they differ: "Keep this one", "Diff",
//! "Open ↗".

use std::collections::HashMap;

use nexus_workbench::branch_changes::DiffStat;
use nexus_workbench::event::{SessionAgent, ThreadStatus, ThreadSummary};
use nexus_workbench::linked::results::ResultStatus;
use nexus_workbench::session_results::ReadResult;
use nexus_workbench::verify::Reason;
use nexus_workbench::verify_judge::JudgePick;
use nexus_workbench::verify_view::{AttemptCheck, CheckWord};

/// Where an attempt is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptState {
    Running,
    NeedsYou,
    Done,
    Failed,
    Stopped,
    /// Archived: discarded, by "Keep this one" on a sibling or by hand.
    Discarded,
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

/// One subsession of a fan-out, as its row shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    pub id: String,
    pub title: String,
    pub agent: SessionAgent,
    pub model: Option<String>,
    pub state: AttemptState,
    /// It works in a worktree on a branch of its own: there is something to merge and diff.
    pub branch: Option<String>,
    /// What its branch changed, as its last turn left it.
    pub stat: Option<DiffStat>,
    /// The first line of its last result.
    pub summary: Option<String>,
    /// Its Tests line, as it wrote it.
    pub tests: Option<String>,
    /// What Nexus found when it ran the project's check on it, once verified fan-out is on ([`FanOut::with_checks`]).
    /// None: it is off, and the row shows the agent's own Tests line.
    pub check: Option<CheckWord>,
    /// The judge's pick, when this is the attempt it recommended and every attempt is still at the commit it read
    /// ([`FanOut::with_checks`]).
    pub recommended: Option<JudgePick>,
    /// "Keep this one" asked first, and why: the row shows the question in place of its buttons.
    pub asking: Option<Reason>,
    pub created_at: i64,
}

/// The subsessions one parent turn started on one task (one `group_id`, one prompt), oldest first. A card needs two at
/// least.
#[derive(Debug, Clone, PartialEq)]
pub struct FanOut {
    pub group: String,
    pub attempts: Vec<Attempt>,
    /// The project command "Check all" runs, once verified fan-out is on and the project marks one
    /// ([`FanOut::with_check_command`]). None: no Check all.
    pub check_command: Option<String>,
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
    match session.status {
        ThreadStatus::Running | ThreadStatus::Starting => AttemptState::Running,
        ThreadStatus::Approval => AttemptState::NeedsYou,
        ThreadStatus::Error => AttemptState::Failed,
        ThreadStatus::Interrupted => AttemptState::Stopped,
        ThreadStatus::Idle => match result.map(|result| result.status) {
            Some(ResultStatus::Failed) => AttemptState::Failed,
            Some(ResultStatus::Stopped) => AttemptState::Stopped,
            // It stopped short of its work, waiting on someone.
            Some(ResultStatus::Stalled) => AttemptState::NeedsYou,
            // A report while it still waits on a watched command or a sub-agent.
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

/// The fan-out subsession `child` belongs to, among `sessions` (every session the app knows): its siblings under
/// `parent` with its `group_id` and its prompt, one task sent to several agents or models. Subsessions one turn started
/// on different tasks share a `group_id` too, and stay single cards (board P2). None when it has no group, its prompt
/// is unknown, or fewer than two share both. `prompt`: what each subsession's `start_session` call asked, by session
/// id ([`prompt_of`]). `results`: the latest result of each, by session id, read from the parent's transcript.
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
    // Prompts are read only for a group of two or more: most subsessions are alone in their turn.
    if in_group.len() < 2 {
        return None;
    }
    let task = prompt(child)?;
    let mut members: Vec<&ThreadSummary> = in_group
        .into_iter()
        .filter(|session| session.id == child || prompt(&session.id).as_deref() == Some(task.as_str()))
        .collect();
    if members.len() < 2 {
        return None;
    }
    members.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
    let attempts = members
        .into_iter()
        .map(|session| {
            let result = results.get(&session.id);
            let worktree = session.worktree.as_ref().filter(|worktree| worktree.review.is_none());
            Attempt {
                id: session.id.clone(),
                title: session.title.clone(),
                agent: session.agent,
                model: session.model.clone(),
                state: state_of(session, result),
                branch: worktree.map(|worktree| worktree.branch.clone()),
                stat: worktree
                    .and_then(|worktree| worktree.changes.as_ref())
                    .map(|changes| changes.stat()),
                summary: result.and_then(|result| first_line(&result.text)),
                tests: result.and_then(|result| result.tests.clone()),
                check: None,
                recommended: None,
                asking: None,
                created_at: session.created_at,
            }
        })
        .collect();
    Some(FanOut {
        group,
        attempts,
        check_command: None,
    })
}

/// The subsessions of `parent` that belong to a fan-out and have a branch to check: two or more share a `group_id`.
/// At most [`MAX_CHECKED`], the most the host reads in one call.
pub fn fan_out_members(parent: &str, sessions: &[&ThreadSummary]) -> Vec<String> {
    let own = |session: &&&ThreadSummary| session.parent_thread_id.as_deref() == Some(parent);
    let mut groups: HashMap<&str, usize> = HashMap::new();
    for session in sessions.iter().filter(own) {
        if let Some(group) = session.group_id.as_deref() {
            *groups.entry(group).or_default() += 1;
        }
    }
    sessions
        .iter()
        .filter(own)
        .filter(|session| session.group_id.as_deref().is_some_and(|group| groups[group] >= 2))
        .filter(|session| {
            session
                .worktree
                .as_ref()
                .is_some_and(|worktree| worktree.review.is_none())
        })
        .take(MAX_CHECKED)
        .map(|session| session.id.clone())
        .collect()
}

/// The most attempts one read of the checks asks about.
pub const MAX_CHECKED: usize = 32;

/// Where the `start_session` row that started `child` sits: the card for its fan-out's first attempt, folded into it
/// for the others, and None (its own row) outside a fan-out.
pub fn slot(fan_out: Option<FanOut>, child: &str) -> Option<CompareSlot> {
    let fan_out = fan_out?;
    Some(if fan_out.attempts.first().is_some_and(|first| first.id == child) {
        CompareSlot::Card(fan_out)
    } else {
        CompareSlot::Folded
    })
}

/// The first line of a result with words in it.
fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("Tests:"))
        .map(str::to_string)
}

impl FanOut {
    /// What the attempts were for: the first one's title (attempts at one task share it).
    pub fn title(&self) -> &str {
        self.attempts.first().map_or("", |attempt| attempt.title.as_str())
    }

    /// The header: "Fix flaky checkout test · 3 attempts · 2 done", with "· 1 failed" when any failed.
    pub fn header(&self) -> String {
        let count = |state: AttemptState| self.attempts.iter().filter(|attempt| attempt.state == state).count();
        let mut header = format!(
            "{} · {} attempts · {} done",
            self.title(),
            self.attempts.len(),
            count(AttemptState::Done)
        );
        let failed = count(AttemptState::Failed);
        if failed > 0 {
            header.push_str(&format!(" · {failed} failed"));
        }
        header
    }

    /// The fan-out with each attempt's check as `checks` last read it (by session id). An attempt Nexus never checked
    /// reads as [`CheckWord::NeverChecked`]. Call it only while verified fan-out is on: it replaces the Tests line.
    pub fn with_checks(mut self, checks: &HashMap<String, AttemptCheck>) -> FanOut {
        for attempt in &mut self.attempts {
            let read = checks.get(&attempt.id);
            attempt.check = Some(read.map_or(CheckWord::NeverChecked, |check| check.word));
            attempt.recommended = read.and_then(|check| check.recommended.clone());
        }
        self
    }

    /// The fan-out with the project's check command, by its id. Call it only while verified fan-out is on.
    pub fn with_check_command(mut self, command: Option<String>) -> FanOut {
        self.check_command = command;
        self
    }

    /// The fan-out with the attempt whose "Keep this one" asks first, and why (`CompareChecks::asking`).
    pub fn with_asking(mut self, asking: Option<&(String, Reason)>) -> FanOut {
        for attempt in &mut self.attempts {
            attempt.asking = asking.filter(|(id, _)| *id == attempt.id).map(|(_, reason)| *reason);
        }
        self
    }

    /// The attempts "Check all" queues: done, with a branch, and with no check waiting, running or passed on the head.
    pub fn checkable(&self) -> Vec<String> {
        self.attempts
            .iter()
            .filter(|attempt| attempt.state == AttemptState::Done && attempt.branch.is_some())
            .filter(|attempt| {
                !matches!(
                    attempt.check,
                    Some(CheckWord::Waiting | CheckWord::Checking | CheckWord::Passed)
                )
            })
            .map(|attempt| attempt.id.clone())
            .collect()
    }

    /// The attempts whose check waits or runs, which "Stop checks" ends. Empty while verified fan-out is off.
    pub fn in_flight(&self) -> Vec<String> {
        self.attempts
            .iter()
            .filter(|attempt| matches!(attempt.check, Some(CheckWord::Waiting | CheckWord::Checking)))
            .map(|attempt| attempt.id.clone())
            .collect()
    }

    /// The attempts "Stop all" stops: those still working or waiting on the person. Stop all shows while any is.
    pub fn stoppable(&self) -> Vec<String> {
        self.attempts
            .iter()
            .filter(|attempt| matches!(attempt.state, AttemptState::Running | AttemptState::NeedsYou))
            .map(|attempt| attempt.id.clone())
            .collect()
    }
}

impl Attempt {
    /// What its row offers: a running one opens; a finished one with a branch keeps (done only) and diffs; a
    /// discarded one offers nothing.
    pub fn actions(&self) -> Vec<AttemptAction> {
        match self.state {
            AttemptState::Running | AttemptState::NeedsYou => vec![AttemptAction::Open],
            AttemptState::Discarded => vec![],
            AttemptState::Done if self.branch.is_some() => vec![AttemptAction::Keep, AttemptAction::Diff],
            AttemptState::Done | AttemptState::Failed | AttemptState::Stopped => match self.branch {
                Some(_) => vec![AttemptAction::Diff],
                None => vec![AttemptAction::Open],
            },
        }
    }

    /// Its state word after its agent and model, the canon's: "running · 6m" while it works.
    pub fn state_word(&self, now_ms: i64) -> String {
        match self.state {
            AttemptState::Running => format!("running · {}", crate::code::age(self.created_at, now_ms)),
            AttemptState::NeedsYou => "Needs you".into(),
            AttemptState::Done => String::new(),
            AttemptState::Failed => "Failed".into(),
            AttemptState::Stopped => "Stopped".into(),
            AttemptState::Discarded => "Discarded".into(),
        }
    }

    /// The right side of the row's head: its state word, and once it is done Nexus's verdict on its check (the head's
    /// space is free then). The tone says how the view colors the word.
    pub fn head_word(&self, now_ms: i64) -> (String, Tone) {
        match (self.state, self.check) {
            (AttemptState::Done, Some(word)) => (check_label(word).to_string(), check_tone(word)),
            _ => (self.state_word(now_ms), Tone::Faint),
        }
    }

    /// The judge's pick, shown on a finished attempt only: a discarded or stopped one is not offered any more.
    pub fn judge_pick(&self) -> Option<&JudgePick> {
        self.recommended.as_ref().filter(|_| self.state == AttemptState::Done)
    }

    /// Its numbers: "+14 −3 · 1 file · Tests: 50/50 ×20 runs" once finished, "+31 −22 so far" while it works. None
    /// when there is nothing to say. With verified fan-out on, Nexus's verdict is in the head ([`Attempt::head_word`]),
    /// not here.
    pub fn stat_line(&self) -> Option<String> {
        let stat = self.stat.map(|stat| {
            let lines = format!("+{} −{}", stat.added, stat.removed);
            match self.state {
                AttemptState::Running | AttemptState::NeedsYou => format!("{lines} so far"),
                _ => format!(
                    "{lines} · {} {}",
                    stat.files,
                    if stat.files == 1 { "file" } else { "files" }
                ),
            }
        });
        // With verified fan-out on, Nexus's own verdict takes the place of the agent's claim.
        let tests = match self.check {
            Some(_) => None,
            None => self.tests.clone(),
        }
        .filter(|_| !matches!(self.state, AttemptState::Running | AttemptState::NeedsYou));
        match (stat, tests) {
            (Some(stat), Some(tests)) => Some(format!("{stat} · {tests}")),
            (stat, tests) => stat.or(tests),
        }
    }
}

/// The word for an attempt's check, as its row says it.
pub fn check_label(word: CheckWord) -> &'static str {
    word.label()
}

/// Which status color a word on the row takes. The view maps each tone to a `Palette` token. A hue carries status
/// only: a pass is the presence green, a failure the text-safe red, and the rest stay in the monochrome text tones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Passed,
    Failed,
    /// The branch moved after the check.
    Stale,
    /// A check runs.
    Checking,
    /// Queued: `text_2`.
    Quiet,
    /// Nothing to report: `text_3`.
    Faint,
}

/// The tone of an attempt's verdict.
pub fn check_tone(word: CheckWord) -> Tone {
    match word {
        CheckWord::Passed => Tone::Passed,
        CheckWord::Failed | CheckWord::CouldNotRun => Tone::Failed,
        CheckWord::Stale => Tone::Stale,
        CheckWord::Checking => Tone::Checking,
        CheckWord::Waiting => Tone::Quiet,
        CheckWord::NeverChecked | CheckWord::Stopped => Tone::Faint,
    }
}

/// What the row says when "Keep this one" asks first, before its two buttons.
pub fn keep_question(reason: Reason) -> &'static str {
    match reason {
        Reason::NeverChecked => "Not checked yet",
        Reason::Checking => "Its check is not done",
        Reason::Stale => "Changed since its last check",
        Reason::NotPassed => "Its last check did not pass",
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
