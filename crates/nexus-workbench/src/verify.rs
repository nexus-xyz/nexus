//! The verdicts for the attempts of one project: which check runs next, what a verdict is worth after the branch
//! moves, and when "Keep this one" must ask first.
//!
//! This module is pure. It does no I/O and reads no clock: the caller passes `now` (epoch ms) with each [`Event`] and
//! carries out each returned [`Effect`]. The rules:
//! - One check runs at a time. Requests wait in the order they were made.
//! - A check names the commit it ran on. A verdict counts as a pass only while that commit is still the attempt's
//!   head ([`Attempt::fresh_pass`]).
//! - A result for a check that is not running is ignored, so a late result never replaces a newer one.
//! - A running check that outlives its time limit ends as [`Outcome::CouldNotRun`].
//! - Keep asks first unless the attempt has a fresh pass ([`Machine::keep_reason`]).
//! - One attempt of a group is kept. Its siblings are discarded once the merge succeeds, and a discarded attempt
//!   never comes back by itself.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

pub type AttemptId = String;
/// Counts up with each accepted request, so a larger id is a later request.
pub type CheckId = u64;
pub type Commit = String;

/// How long a check may run before it ends as [`Outcome::CouldNotRun`], unless the project sets another limit. It
/// covers a cold build of a large project, and still frees the queue when a check hangs.
pub const CHECK_LIMIT: Duration = Duration::from_secs(15 * 60);

/// How a check that ran ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Failed,
    /// The command did not start, or it ran past its time limit.
    CouldNotRun,
    /// The person stopped it.
    Stopped,
}

/// What one check found, tied to the commit it ran on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub check: CheckId,
    pub commit: Commit,
    pub outcome: Outcome,
}

/// Where an attempt stands in its group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Open,
    /// Keep was answered and the merge runs.
    Merging,
    Kept,
    Discarded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// The fan-out it belongs to.
    pub group: String,
    /// The commit its branch is at now.
    pub head: Commit,
    pub standing: Standing,
    /// The last check that ended. None until one does.
    pub verdict: Option<Verdict>,
}

impl Attempt {
    /// The last check passed, and on the commit the branch is at now.
    pub fn fresh_pass(&self) -> bool {
        self.verdict
            .as_ref()
            .is_some_and(|verdict| verdict.outcome == Outcome::Passed && verdict.commit == self.head)
    }
}

/// The check that runs now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    pub check: CheckId,
    pub attempt: AttemptId,
    pub commit: Commit,
    /// Epoch ms. From then on the check ends as [`Outcome::CouldNotRun`].
    pub deadline: i64,
}

/// A request that waits for its turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub check: CheckId,
    pub attempt: AttemptId,
}

/// Why Keep asks before it merges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    NeverChecked,
    /// A check waits or runs for this attempt.
    Checking,
    /// The last check ran on an older commit than the branch's head.
    Stale,
    /// The last check on the current head did not pass.
    NotPassed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// An attempt of a fan-out exists, with its branch at `head`.
    Track {
        attempt: AttemptId,
        group: String,
        head: Commit,
    },
    /// The person asked to check the attempt.
    Request { attempt: AttemptId },
    /// The attempt's branch moved.
    HeadMoved { attempt: AttemptId, head: Commit },
    /// The runner reports how check `check` ended.
    Finished { check: CheckId, outcome: Outcome },
    /// The person stopped the attempt's check, waiting or running.
    StopCheck { attempt: AttemptId },
    /// The person chose "Keep this one". `confirmed`: they answered the question [`Effect::Ask`] raised.
    Keep { attempt: AttemptId, confirmed: bool },
    /// The merge of a kept attempt succeeded.
    Merged { attempt: AttemptId },
    /// The merge did not happen, for a conflict for example.
    MergeFailed { attempt: AttemptId },
    /// The person discarded the attempt by hand.
    Discard { attempt: AttemptId },
    /// Time passed.
    Tick,
}

/// What the caller does next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Run the check command in the attempt's worktree, on `commit`.
    Run {
        check: CheckId,
        attempt: AttemptId,
        commit: Commit,
    },
    /// End the process of a check that no longer counts.
    Stop { check: CheckId },
    /// Ask the person before the merge.
    Ask { attempt: AttemptId, reason: Reason },
    /// Merge the attempt into its parent.
    Merge { attempt: AttemptId },
}

#[derive(Debug, Clone)]
pub struct Machine {
    limit_ms: i64,
    attempts: BTreeMap<AttemptId, Attempt>,
    waiting: VecDeque<Waiting>,
    running: Option<Running>,
    next: CheckId,
}

impl Machine {
    /// A machine whose checks end as [`Outcome::CouldNotRun`] after `limit`.
    pub fn new(limit: Duration) -> Machine {
        Machine {
            limit_ms: i64::try_from(limit.as_millis()).unwrap_or(i64::MAX),
            attempts: BTreeMap::new(),
            waiting: VecDeque::new(),
            running: None,
            next: 1,
        }
    }

    pub fn attempt(&self, id: &str) -> Option<&Attempt> {
        self.attempts.get(id)
    }

    pub fn attempts(&self) -> impl Iterator<Item = (&AttemptId, &Attempt)> {
        self.attempts.iter()
    }

    pub fn running(&self) -> Option<&Running> {
        self.running.as_ref()
    }

    /// The requests that wait, in the order they will start.
    pub fn waiting(&self) -> impl Iterator<Item = &Waiting> {
        self.waiting.iter()
    }

    /// Why Keep on `id` asks first. None: it has a fresh pass, so Keep goes ahead.
    pub fn keep_reason(&self, id: &str) -> Option<Reason> {
        let attempt = self.attempts.get(id)?;
        if self.checking(id) {
            return Some(Reason::Checking);
        }
        match &attempt.verdict {
            None => Some(Reason::NeverChecked),
            Some(verdict) if verdict.commit != attempt.head => Some(Reason::Stale),
            Some(verdict) if verdict.outcome != Outcome::Passed => Some(Reason::NotPassed),
            Some(_) => None,
        }
    }

    /// Takes one event at `now` and says what to do about it.
    pub fn apply(&mut self, now: i64, event: Event) -> Vec<Effect> {
        let mut effects = Vec::new();
        match event {
            Event::Track { attempt, group, head } => {
                // An attempt that joins a group after its winner was kept has nothing left to win.
                let decided = self
                    .attempts
                    .values()
                    .any(|other| other.group == group && other.standing == Standing::Kept);
                self.attempts.entry(attempt).or_insert(Attempt {
                    group,
                    head,
                    standing: if decided { Standing::Discarded } else { Standing::Open },
                    verdict: None,
                });
            }
            Event::Request { attempt } => self.request(&attempt),
            Event::HeadMoved { attempt, head } => {
                if let Some(found) = self.attempts.get_mut(&attempt) {
                    found.head = head;
                }
            }
            Event::Finished { check, outcome } => {
                if self.running.as_ref().is_some_and(|run| run.check == check) {
                    self.end_running(outcome);
                }
            }
            Event::StopCheck { attempt } => self.purge(&attempt, &mut effects),
            Event::Keep { attempt, confirmed } => self.keep(attempt, confirmed, &mut effects),
            Event::Merged { attempt } => self.merged(&attempt, &mut effects),
            Event::MergeFailed { attempt } => {
                self.set_standing(&attempt, Standing::Merging, Standing::Open);
            }
            Event::Discard { attempt } => {
                if self.set_standing(&attempt, Standing::Open, Standing::Discarded) {
                    self.purge(&attempt, &mut effects);
                }
            }
            Event::Tick => {}
        }
        self.expire(now, &mut effects);
        self.start_next(now, &mut effects);
        effects
    }

    fn checking(&self, id: &str) -> bool {
        self.running.as_ref().is_some_and(|run| run.attempt == id) || self.waiting.iter().any(|wait| wait.attempt == id)
    }

    fn request(&mut self, id: &str) {
        let open = self
            .attempts
            .get(id)
            .is_some_and(|attempt| attempt.standing == Standing::Open);
        if open && !self.checking(id) {
            self.waiting.push_back(Waiting {
                check: self.next,
                attempt: id.to_string(),
            });
            self.next += 1;
        }
    }

    fn keep(&mut self, id: AttemptId, confirmed: bool, effects: &mut Vec<Effect>) {
        let Some(attempt) = self.attempts.get(&id) else {
            return;
        };
        let group_busy = self
            .attempts
            .values()
            .any(|other| other.group == attempt.group && matches!(other.standing, Standing::Merging | Standing::Kept));
        if attempt.standing != Standing::Open || group_busy {
            return;
        }
        if let Some(reason) = self.keep_reason(&id)
            && !confirmed
        {
            effects.push(Effect::Ask { attempt: id, reason });
            return;
        }
        self.purge(&id, effects);
        self.set_standing(&id, Standing::Open, Standing::Merging);
        effects.push(Effect::Merge { attempt: id });
    }

    fn merged(&mut self, id: &str, effects: &mut Vec<Effect>) {
        if !self.set_standing(id, Standing::Merging, Standing::Kept) {
            return;
        }
        let Some(group) = self.attempts.get(id).map(|attempt| attempt.group.clone()) else {
            return;
        };
        let mut discarded = Vec::new();
        for (other, attempt) in &mut self.attempts {
            if attempt.group == group && attempt.standing == Standing::Open {
                attempt.standing = Standing::Discarded;
                discarded.push(other.clone());
            }
        }
        for sibling in discarded {
            self.purge(&sibling, effects);
        }
    }

    /// Moves `id` from `from` to `to`. False when it is not at `from`.
    fn set_standing(&mut self, id: &str, from: Standing, to: Standing) -> bool {
        match self.attempts.get_mut(id) {
            Some(attempt) if attempt.standing == from => {
                attempt.standing = to;
                true
            }
            _ => false,
        }
    }

    /// Drops the attempt's waiting request, and stops its check if it runs.
    fn purge(&mut self, id: &str, effects: &mut Vec<Effect>) {
        self.waiting.retain(|wait| wait.attempt != id);
        if let Some(run) = self.running.as_ref().filter(|run| run.attempt == id) {
            effects.push(Effect::Stop { check: run.check });
            self.end_running(Outcome::Stopped);
        }
    }

    fn end_running(&mut self, outcome: Outcome) {
        let Some(run) = self.running.take() else {
            return;
        };
        if let Some(attempt) = self.attempts.get_mut(&run.attempt) {
            attempt.verdict = Some(Verdict {
                check: run.check,
                commit: run.commit,
                outcome,
            });
        }
    }

    fn expire(&mut self, now: i64, effects: &mut Vec<Effect>) {
        if let Some(run) = self.running.as_ref().filter(|run| now >= run.deadline) {
            effects.push(Effect::Stop { check: run.check });
            self.end_running(Outcome::CouldNotRun);
        }
    }

    /// Starts the oldest request when no check runs. A waiting attempt is open: leaving that state drops its request.
    fn start_next(&mut self, now: i64, effects: &mut Vec<Effect>) {
        if self.running.is_some() {
            return;
        }
        let Some(wait) = self.waiting.pop_front() else {
            return;
        };
        let Some(commit) = self.attempts.get(&wait.attempt).map(|attempt| attempt.head.clone()) else {
            return;
        };
        effects.push(Effect::Run {
            check: wait.check,
            attempt: wait.attempt.clone(),
            commit: commit.clone(),
        });
        self.running = Some(Running {
            check: wait.check,
            attempt: wait.attempt,
            commit,
            deadline: now.saturating_add(self.limit_ms),
        });
    }
}
