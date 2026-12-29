//! The person's plan is used up, and its maker would go on with paid credits: Claude's usage credits, or Codex's. Neither
//! asks first. So Nexus stops the session at the first report of it ([`PastPlan`]), and the session waits for the reset
//! as it does at any limit ([`crate::usage::limit_stop::after`]).
//!
//! A refused call costs nothing, so a message may try again there. Here it would cost the person money: it is kept
//! ([`crate::kept_line`]) and goes at the reset. Only the person's press, in this session, lets the credits pay, and
//! only until the plan resets. The press is kept as a way back to the plan ([`PlanBack`]) in a session that is on it.

use crate::driver::PastPlan;
use crate::event::{LimitStop, SessionAgent, ThreadSummary, TurnStatus, Via, WbEvent};
use crate::limit_stop::resets_soon;
use crate::linked::Halt;
use crate::plan_then_key::{self, PlanBack};
use crate::restart_resume::is_cut;
use crate::{InterruptSource, Live, RESET_GRACE_MS, Result, TaskAsk, Workbench, now_ms, work_owner};

/// What the person's plan said about a run's calls, until its turn ends.
#[derive(Default)]
pub(crate) struct AtLimit {
    /// The plan refused the last call at its usage limit, which resets then (epoch milliseconds, when the agent said).
    /// None once a call goes through. A turn that fails meanwhile stopped at the limit.
    pub refused: Option<Option<i64>>,
    /// Nexus stops the turn under way, because the plan's maker would take paid credits for the next call.
    pub past_plan: bool,
}

impl AtLimit {
    /// The plan answered a call. While Nexus stops the turn, that stop stands.
    pub fn answered(&mut self, refused: Option<Option<i64>>) {
        if !self.past_plan {
            self.refused = refused;
        }
    }
}

/// Why a message that is not the person's does not start a turn here.
pub(crate) const WAITS: &str = "This session waits until its plan resets. Only the person can let paid credits go on.";
/// Why the agent's own command does not run here.
const NO_COMMAND: &str = "This session waits until its plan resets. The agent's own commands wait too.";

/// The credits pay for `summary` past its plan, because the person said so. None once the plan has reset.
pub(crate) fn picked(workbench: &Workbench, summary: &ThreadSummary) -> Option<PlanBack> {
    if summary.via != Via::Subscription || summary.provider.is_some() {
        return None;
    }
    let back = workbench.reader().plan_back(&summary.id).ok()??;
    (back.agent == summary.agent && back.account == summary.account && !plan_then_key::is_due(&back)).then_some(back)
}

/// What the agent just reported, when the session has to stop for it. A person who chose fast mode chose what it costs.
fn stops_for(workbench: &Workbench, summary: &ThreadSummary, past_plan: Option<PastPlan>) -> Option<PastPlan> {
    past_plan
        .filter(|past| past.used_up || !summary.fast)
        .filter(|_| summary.via == Via::Subscription && summary.provider.is_none())
        .filter(|_| picked(workbench, summary).is_none())
}

/// The agent reported how `summary`'s plan stands. Stops the session when the next call would cost credits.
pub(crate) fn reported(
    workbench: &Workbench,
    summary: &ThreadSummary,
    live: &Live,
    past_plan: Option<PastPlan>,
    at: i64,
) -> Result<()> {
    let Some(past) = stops_for(workbench, summary, past_plan) else {
        return Ok(());
    };
    let resets_at = past
        .resets_at
        .filter(|resets_at| *resets_at > at)
        .unwrap_or_else(|| plan_then_key::resets_at(workbench, summary));
    let model = live.state().connection.model.clone().or_else(|| summary.model.clone());
    workbench.record_plan_refusal(summary, model, at, Some(resets_at));
    stop(workbench, &summary.id, live, resets_at)
}

/// How the turn that [`stop`] stopped leaves the session: its stop, or that it moves to another account now. `owes`:
/// there is something to go on with. There is nothing when the turn had ended well, or the person stopped it.
pub(crate) fn ended(
    workbench: &Workbench,
    thread_id: &str,
    resets_at: Option<i64>,
    owes: bool,
    by_person: bool,
) -> Result<(Option<LimitStop>, bool)> {
    let stop = workbench.limit_stop(thread_id, resets_at)?.map(|stop| LimitStop {
        scheduled: stop.scheduled && (owes || !by_person),
        credits: true,
        ..stop
    });
    Ok((stop, stop.is_none() && owes))
}

/// Why a message does not even wait for the reset. `not_person`: something else than the person sends it.
pub(crate) fn refusal(not_person: bool, text: &str) -> Option<&'static str> {
    match not_person {
        true => Some(WAITS),
        false => crate::commands::native_name(text).map(|_| NO_COMMAND),
    }
}

/// Stops the session's turn and its background agents. `resets_at`: when the plan has room again. The stop is saved
/// first, so a crash before the turn ends starts nothing on the credits.
fn stop(workbench: &Workbench, thread_id: &str, live: &Live, resets_at: i64) -> Result<()> {
    let working = {
        let mut state = live.state();
        if state.limit.past_plan {
            return Ok(());
        }
        let working = state.has_open_turn();
        state.limit.past_plan = working;
        if working {
            state.limit.refused = Some(Some(resets_at));
        }
        working
    };
    if let Some(stop) = workbench.limit_stop(thread_id, Some(resets_at))? {
        workbench.change_at(thread_id, false, |record| {
            record.summary.limited = Some(LimitStop { credits: true, ..stop });
        })?;
    }
    if working {
        workbench.stop_turn(thread_id, InterruptSource::PastPlan)?;
    }
    let must_be_ready = crate::harness::harness(live.agent)
        .linked_policy()
        .children_ready_to_count;
    let agents = live.state().book.running_agents(must_be_ready);
    let Some(run) = workbench.live(thread_id) else {
        return Ok(());
    };
    for task in agents {
        let (this, id, run) = (workbench.clone(), thread_id.to_string(), run.clone());
        nexus_task::spawn(async move {
            if let Err(error) = this.ask_about_task_on(&id, &run, TaskAsk::Stop(&task)).await {
                eprintln!("nexus-workbench: {id}: {task}: {error}");
            }
        });
    }
    Ok(())
}

/// The error of a turn that [`stop`] ended, in the words Claude Code uses when the plan refuses a call.
pub(crate) fn error(agent: SessionAgent, resets_at: Option<i64>) -> String {
    let plan = crate::accounts::plan(agent);
    match resets_at {
        Some(at) => format!("{plan} AI usage limit reached|{}", at / 1000),
        None => format!("{plan} AI usage limit reached"),
    }
}

/// Whether what is sent to `summary` now would cost credits that the person did not pick.
pub(crate) fn holds(workbench: &Workbench, summary: &ThreadSummary) -> bool {
    let Some(stop) = summary.limited.filter(|stop| stop.credits) else {
        return false;
    };
    stop.resets_at
        .is_some_and(|at| now_ms() < at.saturating_add(RESET_GRACE_MS))
        // Another account of the person has room by now: the message goes there.
        && workbench.limit_stop(&summary.id, stop.resets_at).is_ok_and(|stop| stop.is_some())
}

pub(crate) fn waits(workbench: &Workbench, thread_id: &str) -> bool {
    let summary = workbench.reader().thread(thread_id).ok().flatten();
    summary.is_some_and(|record| holds(workbench, &record.summary))
}

/// A message is kept for the reset: the session goes on by itself then, also when nothing waited before.
pub(crate) fn goes_at_reset(workbench: &Workbench, thread_id: &str) -> Result<()> {
    workbench
        .change_at(thread_id, false, |record| {
            if let Some(stop) = record.summary.limited.as_mut() {
                stop.scheduled = stop.resets_at.is_some();
            }
        })
        .map(|_| ())
}

/// Whether the session's last turn did not come to its end: the plan stopped it, or Nexus itself did before the stop for
/// the plan was through.
fn owes_turn(workbench: &Workbench, thread_id: &str) -> Result<bool> {
    let Some(mark) = workbench.reader().turn_mark(thread_id, i64::MAX)? else {
        return Ok(true);
    };
    Ok(match mark.event {
        WbEvent::TurnEnd {
            status: TurnStatus::Interrupted,
            ..
        } => {
            let since = workbench.reader().events_after(thread_id, mark.seq)?;
            Halt::of(&workbench.record(thread_id)?).is_none() && since.iter().any(|row| is_cut(&row.event))
        }
        WbEvent::TurnEnd { status, .. } => status == TurnStatus::Error,
        _ => true,
    })
}

/// The session goes on: the turn that was cut, with the kept messages behind it. After a turn that had ended, only the
/// kept messages, and nothing when there are none.
pub(crate) async fn go_on(workbench: &Workbench, thread_id: &str) -> Result<()> {
    if owes_turn(workbench, thread_id)? {
        return workbench.resume(thread_id).await;
    }
    match workbench.kept(thread_id, None)?.first() {
        Some(kept) => workbench.send_kept(thread_id, kept.seq),
        None => Ok(()),
    }
}

/// The person's press: the credits pay for this session past the plan, until it resets. One that waits goes on now.
pub(crate) fn person_picks_credits(workbench: &Workbench, thread_id: &str) -> Result<()> {
    let gate = workbench.settings_gate(thread_id);
    let held = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let summary = workbench.record(thread_id)?.summary;
    if picked(workbench, &summary).is_some() {
        return Ok(());
    }
    let Some(stop) = summary.limited.filter(|stop| stop.credits) else {
        return Err("This session does not wait for a plan that has credits.".into());
    };
    let resets_at = plan_then_key::resets_at(workbench, &summary);
    let stored = {
        let store = workbench.store();
        let mut record = store.thread(thread_id)?.ok_or("This session was deleted.")?;
        if record.summary.via != Via::Subscription || record.summary.dormant() || !store.keeps_plan_back()? {
            return Err("The session changed. Try again.".into());
        }
        let summary = &mut record.summary;
        summary.limited = Some(plan_then_key::goes_on_now(stop));
        let back = PlanBack {
            resets_at,
            agent: summary.agent,
            account: summary.account.clone(),
            pinned: false,
            model: summary.model.clone(),
            named: summary.model.clone().unwrap_or_default(),
            fast: summary.fast,
            effort: summary.effort,
            credits: true,
        };
        let plan = crate::accounts::plan(summary.agent);
        let said = WbEvent::notice(format!(
            "On {plan} usage credits until your plan resets {}.",
            resets_soon(resets_at, now_ms(), &chrono::Local)
        ));
        store.save_payer(&record, Some(&back), &said)?
    };
    plan_then_key::payer_saved(workbench, thread_id, stored);
    drop(held);
    // A turn that is being stopped goes on when it has ended ([`plan_then_key::payer_was_picked`]).
    let ending = workbench
        .live(thread_id)
        .is_some_and(|live| live.state().limit.past_plan);
    if !ending {
        let (this, id) = (workbench.clone(), thread_id.to_string());
        nexus_task::spawn(async move { continue_scheduled(&this, &id).await });
    }
    Ok(())
}

/// The person's press back: from the next call on, the plan alone pays.
pub(crate) fn person_stops_credits(workbench: &Workbench, thread_id: &str) -> Result<()> {
    let record = workbench.record(thread_id)?;
    let plan = crate::accounts::plan(record.summary.agent);
    let said = WbEvent::notice(format!("Back on your {plan} plan."));
    workbench.store().forget_plan_back(thread_id)?;
    workbench.append(thread_id, said).map(|_| ())
}

/// Sends the Continue of a session's scheduled stop, once.
pub(crate) async fn continue_scheduled(workbench: &Workbench, thread_id: &str) {
    // Still scheduled when its person comes back.
    if work_owner::waits(workbench, thread_id) {
        return;
    }
    // Taken under the store's lock: of two calls, only the first finds it scheduled.
    let mut taken = false;
    let mut credits = false;
    let cleared = workbench.change_at(thread_id, false, |record| {
        if let Some(stop) = record.summary.limited.filter(|stop| stop.scheduled) {
            credits = stop.credits;
            record.summary.limited = None;
            // A dormant session never continues by itself (`snooze.rs`): its stop just goes.
            taken = !record.summary.dormant();
        }
    });
    if cleared.is_err() || !taken {
        return;
    }
    let went = if credits {
        go_on(workbench, thread_id).await
    } else {
        workbench.resume(thread_id).await
    };
    if let Err(error) = went {
        let text = format!("Nexus could not continue this session after its plan's limit reset: {error}");
        let said = workbench
            .append(thread_id, WbEvent::notice(text))
            .and_then(|_| plan_then_key::key_ended(workbench, thread_id, &error, false));
        if let Err(error) = said {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
    }
}
