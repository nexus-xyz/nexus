//! What keeps a schedule's runs in bounds: what a timed run does while a run it started still works ([`Overlap`]), and
//! the time limit that stops a run ([`Schedule::timeout_minutes`]).
//!
//! A schedule keeps the runs it started that still work in [`Schedule::active`], apart from its history. A run is
//! active only for the turn the schedule started: it leaves at its session's first turn end, so the person's own later
//! turns in that session are never stopped, and never hold a run back. A turn that a restart cut and Nexus resumes is
//! still that turn: the run ends where the resumed turn does, and its time limit counts from the resume. A run whose
//! session stopped without that turn ending leaves too.
//!
//! The person hears about a run only when it did not run as expected: it did not start, it timed out, or it was
//! skipped because the last run still worked. The app's notifier shows it ([`crate::hooks::Source::schedule_alert`]),
//! at most once an hour for each schedule, except a time-out, which is said once for its run. A run that needs the
//! person (an approval, a question) already notifies as any session does.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::local_bots::{self, PlanLimit};
use super::{CUT_RUN_WAITS, RunStatus, Schedule};
use crate::Workbench;
use crate::event::{NoticeKind, StoredEvent, TurnStatus, WbEvent};
use crate::restart_resume::{MayGoOn, is_resume};

/// The longest time limit a run may have: a day.
pub const MAX_TIMEOUT_MINUTES: u32 = 24 * 60;
/// Why a timed run was skipped: a run the schedule started still works.
pub const STILL_RUNNING: &str = "Skipped: the last run is still running.";
/// The notification for [`STILL_RUNNING`].
pub(super) const SKIPPED_ALERT: &str = "Nexus skipped a run: the last one is still running.";
/// The notification for a run that did not start, before the error.
pub(super) const FAILED_ALERT: &str = "A run did not start:";
/// The longest a schedule stays quiet after a notification, for the ones that repeat.
pub const ALERT_EVERY_MS: i64 = 60 * 60_000;
/// The note on a run whose session stopped before its turn ended.
const GONE: &str = "its session stopped before the run ended";

/// What a timed run does while a run the schedule started still works.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Overlap {
    /// Skip it, and say so in its runs. A new schedule's default.
    #[default]
    Skip,
    /// Hold one run until the last one ends. A second due run is skipped.
    Queue,
    /// Start it beside the last one: what a schedule saved before this setting does.
    Allow,
}

impl Overlap {
    /// `skip`, `queue` or `allow`, as the agent tools take it.
    pub fn parse(value: &str) -> Option<Overlap> {
        match value {
            "skip" => Some(Overlap::Skip),
            "queue" => Some(Overlap::Queue),
            "allow" => Some(Overlap::Allow),
            _ => None,
        }
    }

    /// A schedule saved before it had the setting keeps running as it did.
    pub(super) fn saved_before() -> Overlap {
        Overlap::Allow
    }
}

/// A run the schedule started whose first turn has not ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveRun {
    pub thread_id: String,
    /// When it started: its time limit counts from here.
    pub at: i64,
}

/// The one run [`Overlap::Queue`] holds until the last run ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queued {
    /// Its time.
    pub slot: i64,
    /// The app process that held it ([`boot`]): after a restart it runs only when the schedule catches up.
    pub boot: String,
}

/// This app process's id, for [`Queued::boot`].
pub fn boot() -> &'static str {
    static BOOT: OnceLock<String> = OnceLock::new();
    BOOT.get_or_init(|| uuid::Uuid::new_v4().simple().to_string())
}

/// What a tick finds of an active run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// Its first turn still works, within its time limit.
    Working,
    /// Its first turn ended: completed, or not.
    Ended { completed: bool },
    /// Its session stopped without that turn ending, or is gone.
    Gone,
    /// It still works past its time limit: stop it.
    TimedOut,
}

/// What `run` is at `now`: `first_turn` is whether its session's first turn ended and completed, `busy` whether the
/// session still works, `timeout_minutes` the schedule's limit.
pub fn settle(
    run: &ActiveRun,
    first_turn: Option<bool>,
    busy: bool,
    now: i64,
    timeout_minutes: Option<u32>,
) -> Settled {
    match first_turn {
        Some(completed) => Settled::Ended { completed },
        None if !busy => Settled::Gone,
        None if timeout_minutes.is_some_and(|minutes| now - run.at >= i64::from(minutes) * 60_000) => Settled::TimedOut,
        None => Settled::Working,
    }
}

/// The note on a run its time limit stopped.
pub fn timed_out(minutes: u32) -> String {
    format!("timed out after {minutes} minutes")
}

/// What a session's log says of the first turn, the run's own.
#[derive(Debug, Default, PartialEq, Eq)]
struct FirstTurn {
    /// Whether it completed, once it ended.
    completed: Option<bool>,
    /// A restart cut it, and nothing resumed it so far.
    cut: bool,
    /// When Nexus last resumed it.
    resumed_at: Option<i64>,
}

impl FirstTurn {
    /// A resume opens the ended turn again. Any other message or turn after its end is not the run's. A turn Nexus
    /// continues by itself (a busy retry, a move to another plan account) has not ended ([`local_bots::continues`]).
    fn of(events: &[StoredEvent], limit: PlanLimit) -> FirstTurn {
        let plain: Vec<WbEvent> = events.iter().map(|stored| stored.event.clone()).collect();
        let mut turn = FirstTurn::default();
        for (at, stored) in events.iter().enumerate() {
            match &stored.event {
                WbEvent::TurnEnd { error: Some(error), .. }
                    if turn.completed.is_none() && local_bots::continues(error, &plain[at + 1..], limit) => {}
                WbEvent::TurnEnd { status, .. } if turn.completed.is_none() => {
                    turn.completed = Some(*status == TurnStatus::Completed);
                }
                event if is_resume(event) => {
                    turn = FirstTurn {
                        resumed_at: Some(stored.at),
                        ..FirstTurn::default()
                    };
                }
                WbEvent::User { .. } | WbEvent::TurnStart { .. } if turn.completed.is_some() => {
                    // Somebody went on by hand: nothing resumes the run's turn.
                    turn.cut = false;
                    break;
                }
                event if matches!(event.notice_kind(), Some(NoticeKind::Cut { .. })) => {
                    turn.cut = turn.completed == Some(false);
                }
                _ => {}
            }
        }
        turn
    }
}

impl Schedule {
    /// Marks the run of session `thread_id` in the history: failed with `note`, when it is still there.
    fn fail_run(&mut self, thread_id: &str, note: &str) {
        for run in &mut self.runs {
            if run.thread_id.as_deref() == Some(thread_id) && run.status == RunStatus::Started {
                run.status = RunStatus::Failed;
                run.note = Some(note.to_string());
            }
        }
    }

    /// Whether the run of session `thread_id` waits for its person, said on the run. Whether that is new.
    fn says_cut_run_waits(&mut self, thread_id: &str, waits: bool) -> bool {
        let mut changed = false;
        for run in &mut self.runs {
            let said = run.note.as_deref() == Some(CUT_RUN_WAITS);
            if run.thread_id.as_deref() == Some(thread_id) && run.status == RunStatus::Started && said != waits {
                run.note = waits.then(|| CUT_RUN_WAITS.into());
                changed = true;
            }
        }
        changed
    }

    /// A run it started began: active until its first turn ends.
    pub(super) fn began(&mut self, thread_id: &str, at: i64) {
        if !self.active.iter().any(|run| run.thread_id == thread_id) {
            self.active.push(ActiveRun {
                thread_id: thread_id.to_string(),
                at,
            });
        }
    }
}

impl Workbench {
    /// Settles the active runs of the signed-in organization's schedules ([`settle`]). A run past its time limit is
    /// stopped the way the person's Stop does, marked failed and said.
    pub(super) fn settle_active_runs(&self, now: i64) {
        let scope = self.config().scope;
        // Before the store's lock and the logs ([`Workbench::cut_turn_may_go_on`]).
        let active = self.store().schedules(&scope).unwrap_or_default();
        let may_go_on: HashMap<String, MayGoOn> = active
            .into_iter()
            .flat_map(|(_, schedule)| schedule.active)
            .map(|run| {
                let may = self.cut_turn_may_go_on(&run.thread_id);
                (run.thread_id, may)
            })
            .collect();
        let stopped = {
            let store = self.store();
            let schedules = match store.schedules(&scope) {
                Ok(schedules) => schedules,
                Err(error) => {
                    eprintln!("nexus-workbench: schedules: {error}");
                    return;
                }
            };
            let mut stopped = Vec::new();
            for (owner, mut schedule) in schedules.into_iter().filter(|(_, it)| !it.active.is_empty()) {
                let mut changed = false;
                for mut run in std::mem::take(&mut schedule.active) {
                    let events = self.reader().events_after(&run.thread_id, 0).unwrap_or_default();
                    let record = store.thread(&run.thread_id).ok().flatten();
                    let limit = record
                        .as_ref()
                        .map(|record| PlanLimit::of(&record.summary))
                        .unwrap_or_default();
                    let turn = FirstTurn::of(&events, limit);
                    let may = may_go_on.get(&run.thread_id).copied().unwrap_or(MayGoOn::Soon);
                    // Cut and not resumed yet, or resumed and its agent has no Continue yet.
                    let between = turn.cut || (turn.resumed_at.is_some() && turn.completed.is_none());
                    let going_on = between && may != MayGoOn::No;
                    changed |=
                        schedule.says_cut_run_waits(&run.thread_id, turn.cut && may == MayGoOn::WhenItsPersonIsBack);
                    if going_on && turn.cut {
                        schedule.active.push(run);
                        continue;
                    }
                    run.at = run.at.max(turn.resumed_at.unwrap_or(run.at));
                    let busy = record.as_ref().is_some_and(|record| record.summary.status.busy());
                    match settle(&run, turn.completed, busy || going_on, now, schedule.timeout_minutes) {
                        Settled::Working => schedule.active.push(run),
                        // Its person hears of it when they are back.
                        Settled::TimedOut if !self.in_scope(&owner) => schedule.active.push(run),
                        Settled::Ended { completed } => {
                            if !completed {
                                schedule.fail_run(&run.thread_id, "its turn did not complete");
                            }
                            changed = true;
                        }
                        Settled::Gone => {
                            schedule.fail_run(&run.thread_id, GONE);
                            changed = true;
                        }
                        Settled::TimedOut => {
                            let minutes = schedule.timeout_minutes.unwrap_or_default();
                            schedule.fail_run(&run.thread_id, &timed_out(minutes));
                            stopped.push((schedule.title.clone(), schedule.id.clone(), run.thread_id, minutes));
                            changed = true;
                        }
                    }
                }
                if changed && let Err(error) = store.save_schedule(&scope, &schedule) {
                    eprintln!("nexus-workbench: schedule {}: {error}", schedule.id);
                }
            }
            stopped
        };
        for (title, id, thread_id, minutes) in stopped {
            if let Err(error) = self.stop(&thread_id) {
                eprintln!("nexus-workbench: schedule {id}: stop {thread_id}: {error}");
            }
            let body = format!("Nexus stopped its run: it {}.", timed_out(minutes));
            self.notify_schedule(Some(&thread_id), &title, &body);
        }
    }

    /// Tells the person about a run of schedule `id` that did not run as expected, unless the schedule did less than
    /// [`ALERT_EVERY_MS`] ago: a run skipped every few minutes, or a webhook called again and again, says it once.
    pub(super) fn schedule_alert(&self, id: &str, thread_id: Option<&str>, body: &str) {
        let now = self.config().schedule_clock.now();
        let title = {
            let store = self.store();
            let Ok(Some((owner, mut schedule))) = store.schedule(id) else {
                return;
            };
            if !self.in_scope(&owner) {
                return;
            }
            if schedule.alerted_at.is_some_and(|at| now - at < ALERT_EVERY_MS) {
                return;
            }
            schedule.alerted_at = Some(now);
            if let Err(error) = store.save_schedule(&owner, &schedule) {
                eprintln!("nexus-workbench: schedule {id}: {error}");
            }
            schedule.title
        };
        self.notify_schedule(thread_id, &title, body);
    }

    fn notify_schedule(&self, thread_id: Option<&str>, title: &str, body: &str) {
        if let Some(source) = self.hook_source() {
            source.schedule_alert(thread_id, title, body);
        }
    }
}
