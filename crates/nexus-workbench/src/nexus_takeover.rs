//! A session on the person's plan goes on with Nexus's own agent, on Nexus credits: for a person whose organization has
//! no provider key of its own, and only by their press, in that session, until the plan resets. Then the agent from
//! before goes on, on the plan, in the conversation it left ([`crate::agent_switch`]).
//!
//! The way back is the same row as the organization's key has ([`PlanBack`]). It names another agent than the session
//! has: that is how a session that was taken over is known. The new agent, the row and the Continue it owes are one
//! write, so a crash before the Continue is sent leaves it to [`Workbench::continue_at_resets`].

use std::time::Duration;

use crate::agent_switch::{AgentSwitch, replace_agent};
use crate::event::{LimitStop, SessionAgent, ThreadSummary, Via, WbEvent};
use crate::limit_stop::resets_soon;
use crate::plan_then_key::{self, PlanBack, is_due, payer_saved};
use crate::{Result, Reverting, SEND_GATE_POLL, StopReason, UpdateActivity, Workbench, now_ms};

const WORKS: &str = "Nexus still works in this session. Stop it first, or wait until it ends.";
/// How long a press waits for the turn that the limit ended.
const TURN_ENDS: Duration = Duration::from_secs(10);

/// The way back to the plan and its agent of a session that Nexus's own agent took over.
pub(crate) fn taken_over(workbench: &Workbench, summary: &ThreadSummary) -> Option<PlanBack> {
    if summary.agent != SessionAgent::Nexus {
        return None;
    }
    let back = workbench.reader().plan_back(&summary.id).ok()??;
    (back.agent != SessionAgent::Nexus).then_some(back)
}

/// What a session has once Nexus is done with it: for what outlives the takeover, such as a schedule it makes.
pub(crate) fn as_on_the_plan(workbench: &Workbench, summary: &mut ThreadSummary) {
    if let Some(back) = taken_over(workbench, summary) {
        summary.agent = back.agent;
        summary.via = Via::Subscription;
        summary.account = back.account;
        summary.model = back.model;
        summary.effort = back.effort;
        summary.fast = back.fast;
    }
}

/// The person's press: Nexus's own agent goes on now with a session that waits for its plan.
pub(crate) async fn person_picks_nexus(workbench: &Workbench, thread_id: &str) -> Result<()> {
    let summary = workbench.record(thread_id)?.summary;
    if taken_over(workbench, &summary).is_some() {
        return Ok(());
    }
    if summary.via != Via::Subscription || summary.limited.is_none() {
        return Err("This session does not wait for a plan.".into());
    }
    let model = match &summary.model {
        Some(model) if !nexus_client::agents::is_auto_name(Some(model)) => Some(model.clone()),
        _ => plan_then_key::ran(workbench, thread_id)?,
    };
    let runs = workbench.inner.host.nexus_goes_on(model).await?;
    let deadline = tokio::time::Instant::now() + TURN_ENDS;
    while works(workbench, thread_id) {
        if tokio::time::Instant::now() >= deadline {
            return Err("You can continue once the background tasks of this session end.".into());
        }
        tokio::time::sleep(SEND_GATE_POLL).await;
    }
    take_over(workbench, thread_id, runs).await?;
    let (this, id) = (workbench.clone(), thread_id.to_string());
    nexus_task::spawn(async move { crate::past_plan::continue_scheduled(&this, &id).await });
    Ok(())
}

/// Saves Nexus's own agent, on `model`, as the session's until the reset. The Continue is still owed.
async fn take_over(workbench: &Workbench, thread_id: &str, model: Option<String>) -> Result<()> {
    let _changing = Reverting::hold(workbench, thread_id)?;
    // Read again: the turn that ended may have changed it.
    let summary = workbench.record(thread_id)?.summary;
    let resets_at = plan_then_key::resets_at(workbench, &summary);
    let back = PlanBack {
        resets_at,
        agent: summary.agent,
        account: summary.account.clone(),
        // `save_payer` reads it in the same write.
        pinned: false,
        named: summary.model.clone().unwrap_or_default(),
        model: summary.model.clone(),
        fast: summary.fast,
        effort: summary.effort,
        credits: summary.limited.is_some_and(|stop| stop.credits),
    };
    let target = AgentSwitch {
        expected_agent: summary.agent,
        agent: SessionAgent::Nexus,
        model,
        effort: None,
        via: Via::Nexus,
        account: None,
        fast: false,
    };
    let said = format!(
        "On Nexus credits until your plan resets {}.",
        resets_soon(resets_at, now_ms(), &chrono::Local)
    );
    let owed = summary.limited.map(plan_then_key::goes_on_now);
    change(workbench, thread_id, target, Some(&back), owed, said).await
}

/// Before a message: a session whose plan has reset gets its agent back. Not while Nexus works.
pub(crate) async fn back_at_reset(workbench: &Workbench, thread_id: &str) -> Result<()> {
    let summary = workbench.record(thread_id)?.summary;
    let due = taken_over(workbench, &summary).as_ref().is_some_and(is_due);
    if !due || works(workbench, thread_id) {
        return Ok(());
    }
    match hand_back(workbench, thread_id, false).await {
        // Another message started it meanwhile: this one joins that turn.
        Err(reason) if reason == WORKS => Ok(()),
        done => done,
    }
}

/// Nexus could not go on: the session waits for its plan, as it did before the press. Nothing is tried again.
pub(crate) fn failed(workbench: &Workbench, thread_id: &str) {
    let (this, id) = (workbench.clone(), thread_id.to_string());
    nexus_task::spawn(async move {
        if let Err(error) = hand_back(&this, &id, true).await {
            eprintln!("nexus-workbench: {id}: {error}");
        }
    });
}

/// The agent from before goes on, on the plan. `waits`: the plan has no room yet, so the session waits for its reset.
pub(crate) async fn hand_back(workbench: &Workbench, thread_id: &str, waits: bool) -> Result<()> {
    let (_changing, back) = loop {
        let Some(back) = taken_over(workbench, &workbench.record(thread_id)?.summary) else {
            return Ok(());
        };
        if works(workbench, thread_id) {
            return Err(WORKS.into());
        }
        // Two messages at the reset both come here, and one of them does it.
        match Reverting::hold(workbench, thread_id) {
            Ok(held) if taken_over(workbench, &workbench.record(thread_id)?.summary).is_some() => break (held, back),
            Ok(_) => return Ok(()),
            Err(_) => tokio::time::sleep(SEND_GATE_POLL).await,
        }
    };
    let plan = crate::accounts::plan(back.agent);
    let said = match waits {
        true => format!("Nexus couldn't go on. Waiting for your {plan} plan."),
        false => format!("Back on your {plan} plan."),
    };
    let stop = waits.then_some(LimitStop {
        resets_at: Some(back.resets_at),
        scheduled: true,
        credits: back.credits,
    });
    let target = AgentSwitch {
        expected_agent: SessionAgent::Nexus,
        agent: back.agent,
        model: back.model,
        effort: back.effort,
        via: Via::Subscription,
        account: back.account,
        fast: back.fast,
    };
    change(workbench, thread_id, target, None, stop, said).await
}

fn works(workbench: &Workbench, thread_id: &str) -> bool {
    workbench.live(thread_id).is_some_and(|live| {
        let state = live.state();
        !state.turns.is_empty() || !state.pending.is_empty() || !state.background.is_empty()
    })
}

/// Ends the agent's process and saves the other one in its place, with who pays, the way back and the line that says so.
/// Its subsessions go on: each has a payer of its own. The caller holds the session's gate.
async fn change(
    workbench: &Workbench,
    thread_id: &str,
    target: AgentSwitch,
    back: Option<&PlanBack>,
    limited: Option<LimitStop>,
    said: String,
) -> Result<()> {
    let _activity = UpdateActivity::begin(workbench)?;
    let before = workbench.record(thread_id)?;
    workbench
        .allow_nexus(&before, target.agent)
        .map_err(|error| error.message)?;
    if let Some(live) = workbench.live(thread_id) {
        workbench.stop_live(&live, StopReason::Move, None);
    }
    workbench.settle(thread_id).await?;
    workbench.checkpoint_written(thread_id).await;
    let gate = workbench.settings_gate(thread_id);
    let _settings = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let stored = {
        let store = workbench.store();
        let mut record = store.thread(thread_id)?.ok_or("This session was deleted.")?;
        let changed = record.summary.agent != target.expected_agent
            || record.summary.provider.is_some()
            || (back.is_some() && record.summary.dormant())
            // A session of an organization the person switched away from gets its agent back there too: the change
            // is this computer's, and its next run starts on that organization's kept sign-in.
            || !crate::sign_ins::in_run_scope(workbench, &record.scope);
        if changed || !store.keeps_plan_back()? {
            return Err("The session changed. Try again.".into());
        }
        let (from, to) = (target.expected_agent, target.agent);
        let events = store.events_after(thread_id, 0)?;
        let left = replace_agent(&mut record, &events, target).left;
        record.summary.limited = limited.filter(|_| !record.summary.dormant());
        let event = WbEvent::AgentSwitched {
            from,
            to,
            text: said,
            left,
        };
        store.save_payer(&record, back, &event)?
    };
    workbench.inner.terminals.revoke_agent_input(thread_id);
    payer_saved(workbench, thread_id, stored);
    Ok(())
}

#[cfg(test)]
#[path = "nexus_takeover_tests.rs"]
mod tests;
