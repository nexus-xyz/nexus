//! A session on the person's plan goes on with the organization's own provider key: only when the person says so, for this
//! session, until the plan resets. Then the plan pays again. The agent, its conversation and its model stay. Nothing
//! here is ever done for the person: without their press a used-up plan waits for its reset
//! ([`crate::usage::limit_stop::after`]).
//!
//! The new payer and the Continue it owes are saved in one write: the Continue as a scheduled stop that is due. So a
//! crash before it is sent leaves it to [`Workbench::continue_at_resets`], and whoever takes it first sends it once.

use serde::{Deserialize, Serialize};

use crate::event::{Effort, LimitStop, SessionAgent, ThreadSummary, Via, WbEvent};
use crate::limit_stop::resets_on;
use crate::nexus_takeover::{self, taken_over};
use crate::{Emit, Live, RESET_GRACE_MS, Result, Workbench, driver, now_ms};

/// How long a plan's session window lasts.
const WINDOW_MS: i64 = 5 * 60 * 60 * 1000;

/// How a session on the organization's key gets back on the person's plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlanBack {
    /// When the plan's limit resets, in epoch milliseconds.
    pub resets_at: i64,
    pub agent: SessionAgent,
    /// The plan account it ran on, and whether the person picked it.
    pub account: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    /// What the session had as its model, and the one that is named while the key pays: a default or Auto could mean
    /// another model there.
    pub model: Option<String>,
    pub named: String,
    pub fast: bool,
    #[serde(default)]
    pub effort: Option<Effort>,
    /// Past its limit the plan's maker would take the person's paid credits ([`LimitStop::credits`]).
    #[serde(default)]
    pub credits: bool,
}

/// Whether Gateway or the maker refused the call itself (a budget, a missing key, a model the key has not), as Claude
/// Code reports it. A passing fault is not one: the same payer can take the turn again.
fn refused(error: &str) -> bool {
    error
        .split_once("API Error: ")
        .is_some_and(|(_, rest)| rest.starts_with('4') && !rest.starts_with("408") && !rest.starts_with("409"))
}

/// The way back to the plan of a session that the organization's key pays for now.
pub(crate) fn way_back(workbench: &Workbench, summary: &ThreadSummary) -> Option<PlanBack> {
    let back = workbench.reader().plan_back(&summary.id).ok()??;
    (summary.via == Via::Nexus && summary.agent == back.agent).then_some(back)
}

/// Who pays for a session that comes from another one.
pub(crate) struct Payer {
    pub via: Via,
    pub account: Option<String>,
    /// The key pays there too, and only as long as in the session it comes from.
    pub back: Option<PlanBack>,
}

/// Who pays for what stays after the session or apart from it, such as a schedule or a fork: the plan it goes back to,
/// never the key that stands in for it.
pub(crate) fn lasting_payer(workbench: &Workbench, summary: &ThreadSummary) -> Payer {
    if let Some(back) = taken_over(workbench, summary) {
        return Payer {
            via: Via::Subscription,
            account: back.account,
            back: None,
        };
    }
    let (via, account) = match way_back(workbench, summary) {
        Some(back) => (Via::Subscription, back.account),
        None => (summary.via, summary.account.clone()),
    };
    Payer {
        via,
        account,
        back: None,
    }
}

/// Who pays for a session of `agent` that works for this one: a subsession, a side chat, the one it hands off to. The
/// key too, while the person has this session on it. Another agent has its own plan, and nobody switched that.
pub(crate) fn helpers_payer(workbench: &Workbench, summary: &ThreadSummary, agent: SessionAgent) -> Payer {
    // Nexus's own agent runs on credits only. What it starts of itself hands over with it, at the same reset.
    if let Some(back) = taken_over(workbench, summary).filter(|_| agent == SessionAgent::Nexus) {
        return Payer {
            via: Via::Nexus,
            account: None,
            back: Some(back),
        };
    }
    match way_back(workbench, summary) {
        Some(back) if agent == summary.agent && !is_due(&back) => Payer {
            via: Via::Nexus,
            account: None,
            back: Some(back),
        },
        _ => Payer {
            // The credits that the person let this session use go to its helpers as well, and end with them.
            back: crate::past_plan::picked(workbench, summary).filter(|_| agent == summary.agent),
            ..lasting_payer(workbench, summary)
        },
    }
}

/// Before `session` is saved, which [`helpers_payer`] put on the key: its own way back to the plan. A crash between
/// the two leaves a way back that no session reads, never a session that stays on the key.
pub(crate) fn keep_way_back(workbench: &Workbench, session: &ThreadSummary, back: Option<PlanBack>) -> Result<()> {
    let Some(mut back) = back else { return Ok(()) };
    let model = session.model.as_deref();
    // The model of Nexus's own agent says nothing about the plan's.
    if session.agent == back.agent && model != Some(back.named.as_str()) {
        back.model = model.map(str::to_string);
        back.named = model.unwrap_or_default().to_string();
    }
    workbench.store().save_plan_back(&session.id, &back)
}

/// The person's press: the organization's key pays for this session until the plan resets. One that waits for the reset
/// goes on now.
pub(crate) async fn person_picks_key(workbench: &Workbench, thread_id: &str) -> Result<()> {
    let summary = workbench.record(thread_id)?.summary;
    if way_back(workbench, &summary).is_some() {
        return Ok(());
    }
    let agent = crate::driver::label(summary.agent);
    // Only an agent whose conversation goes on under another login.
    if !Workbench::plan_accounts(&summary).is_some_and(|folders| folders.moves_running_session) {
        return Err(format!(
            "A {agent} session keeps the payer it started with. Start a new session to use your organization's key."
        ));
    }
    // The Continue would go to the agent that still runs on the plan: it can't stop before its background work ends.
    if summary.limited.is_some() && works_in_background(workbench, thread_id) {
        return Err("You can continue once the background tasks of this session end.".into());
    }
    if !workbench.inner.host.own_key_pays(summary.agent).await {
        return Err(format!(
            "Your organization has no API key of its own that {agent} can use."
        ));
    }
    if pay_with_key(workbench, thread_id, resets_at(workbench, &summary))? {
        let (this, id) = (workbench.clone(), thread_id.to_string());
        nexus_task::spawn(async move { this.continue_scheduled(&id).await });
    }
    Ok(())
}

/// When the plan of a session resets: at the limit that stopped it, else at the end of its 5-hour window, as last read.
/// Nobody knows: five hours from now, so the key never pays for longer than one window.
pub(crate) fn resets_at(workbench: &Workbench, summary: &ThreadSummary) -> i64 {
    let now = now_ms();
    let later = |at: &i64| *at > now;
    summary
        .limited
        .and_then(|stop| stop.resets_at)
        .filter(later)
        .or_else(|| {
            workbench
                .session_window_resets(summary.agent, &summary.account)
                .filter(later)
        })
        .unwrap_or(now + WINDOW_MS)
}

/// The model that answered last, as the agent named it: the one of the agent that runs, else of its last saved call.
pub(crate) fn ran(workbench: &Workbench, thread_id: &str) -> Result<Option<String>> {
    let live = workbench.live(thread_id);
    if let Some(model) = live.and_then(|live| live.state().connection.model.clone()) {
        return Ok(Some(model));
    }
    let events = workbench.reader().events_after(thread_id, 0)?;
    Ok(events.into_iter().rev().find_map(|stored| match stored.event {
        WbEvent::Usage {
            model, parent: None, ..
        } => Some(model),
        WbEvent::Session { model, .. } => model,
        _ => None,
    }))
}

/// Saves the key as the payer. Whether a Continue is owed.
fn pay_with_key(workbench: &Workbench, thread_id: &str, resets_at: i64) -> Result<bool> {
    let ran = ran(workbench, thread_id)?;
    let gate = workbench.settings_gate(thread_id);
    let _held = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (stored, goes_on) = {
        let store = workbench.store();
        let mut record = store.thread(thread_id)?.ok_or("This session was deleted.")?;
        let summary = &mut record.summary;
        if summary.via != Via::Subscription || summary.provider.is_some() || summary.dormant() {
            return Err("The session changed. Try again.".into());
        }
        if !store.keeps_plan_back()? {
            return Err("Update Nexus to use your organization's key in this session.".into());
        }
        // Named, so that the key's default cannot stand in for the plan's.
        let named = summary
            .model
            .clone()
            .filter(|model| !nexus_client::agents::is_auto_name(Some(model)))
            .or(ran);
        let back = PlanBack {
            resets_at,
            agent: summary.agent,
            account: summary.account.take(),
            // `save_payer` reads it in the same write.
            pinned: false,
            model: summary.model.clone(),
            named: named.clone().unwrap_or_default(),
            fast: summary.fast,
            effort: summary.effort,
            credits: summary.limited.is_some_and(|stop| stop.credits),
        };
        summary.model = named.or(summary.model.take());
        summary.via = Via::Nexus;
        summary.fast &= driver::fast_allowed(summary.agent, Via::Nexus);
        summary.limited = summary.limited.map(goes_on_now);
        let goes_on = summary.limited.is_some();
        let said = WbEvent::notice(format!(
            "Your organization's key pays until your {} plan resets {}.",
            crate::accounts::plan(back.agent),
            resets_on(resets_at, now_ms(), &chrono::Local)
        ));
        (store.save_payer(&record, Some(&back), &said)?, goes_on)
    };
    payer_saved(workbench, thread_id, stored);
    Ok(goes_on)
}

/// A stop whose Continue is due at once.
pub(crate) fn goes_on_now(stop: LimitStop) -> LimitStop {
    LimitStop {
        // The grace after a reset is for the plan's own clock.
        resets_at: Some(now_ms() - RESET_GRACE_MS),
        scheduled: true,
        ..stop
    }
}

/// The plan's last turn ended at its limit, and the person had picked another payer while it ran: that one takes it on.
pub(crate) fn payer_was_picked(workbench: &Workbench, thread_id: &str) -> Result<()> {
    let summary = workbench.record(thread_id)?.summary;
    // The person's own credits go on in the same agent, so its background work does not matter.
    let key = way_back(workbench, &summary).is_some() && !works_in_background(workbench, thread_id);
    if !key && crate::past_plan::picked(workbench, &summary).is_none() {
        return Ok(());
    }
    workbench.change_at(thread_id, false, |record| {
        record.summary.limited = record.summary.limited.map(goes_on_now);
    })?;
    let (this, id) = (workbench.clone(), thread_id.to_string());
    nexus_task::spawn(async move { this.continue_scheduled(&id).await });
    Ok(())
}

/// The person's own press back: the plan pays from the next message on.
pub(crate) async fn person_picks_plan(workbench: &Workbench, thread_id: &str) -> Result<()> {
    let summary = workbench.record(thread_id)?.summary;
    if taken_over(workbench, &summary).is_some() {
        return nexus_takeover::hand_back(workbench, thread_id, false).await;
    }
    match way_back(workbench, &summary) {
        Some(_) => pay_with_plan(workbench, thread_id, None),
        None if summary.via == Via::Subscription => crate::past_plan::person_stops_credits(workbench, thread_id),
        None => Err("This session did not start on your plan. Start a new one to use it.".into()),
    }
}

fn works_in_background(workbench: &Workbench, thread_id: &str) -> bool {
    let live = workbench.live(thread_id);
    live.is_some_and(|live| !live.state().background.is_empty())
}

pub(crate) fn is_due(back: &PlanBack) -> bool {
    now_ms() >= back.resets_at.saturating_add(RESET_GRACE_MS)
}

/// Before a message: a session whose plan has reset goes back on it. Not while its agent works.
pub(crate) fn back_on_plan(workbench: &Workbench, thread_id: &str, live: Option<&Live>) -> Result<()> {
    let summary = workbench.record(thread_id)?.summary;
    if live.is_some_and(|live| !Workbench::between_turns(live))
        || !way_back(workbench, &summary).as_ref().is_some_and(is_due)
    {
        return Ok(());
    }
    pay_with_plan(workbench, thread_id, None)
}

/// A turn or a start on the organization's key ended in `error`. When the key does not pay for it, the session waits
/// for its plan, as it would without a key. Nothing is tried again.
pub(crate) fn key_ended(workbench: &Workbench, thread_id: &str, error: &str, started: bool) -> Result<()> {
    if taken_over(workbench, &workbench.record(thread_id)?.summary).is_some() {
        nexus_takeover::failed(workbench, thread_id);
        return Ok(());
    }
    if started && !refused(error) {
        return Ok(());
    }
    let summary = workbench.record(thread_id)?.summary;
    match way_back(workbench, &summary) {
        Some(back) => pay_with_plan(workbench, thread_id, Some(back.resets_at)),
        None => Ok(()),
    }
}

/// The plan pays again, with the account and the model from before. `waits_for`: its limit has not reset, so the
/// session continues by itself then.
fn pay_with_plan(workbench: &Workbench, thread_id: &str, waits_for: Option<i64>) -> Result<()> {
    let gate = workbench.settings_gate(thread_id);
    let _held = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let stored = {
        let store = workbench.store();
        let Some(mut record) = store.thread(thread_id)? else {
            return Ok(());
        };
        let summary = &mut record.summary;
        let Some(back) = store.plan_back(thread_id)? else {
            return Ok(());
        };
        if summary.via != Via::Nexus || summary.agent != back.agent {
            return Ok(());
        }
        summary.via = Via::Subscription;
        summary.account = back.account;
        // A model or a speed that the person chose meanwhile stays.
        if summary.model.as_ref() == Some(&back.named) {
            summary.model = back.model;
        }
        summary.fast |= back.fast && !driver::fast_allowed(back.agent, Via::Nexus);
        if waits_for.is_some() && !summary.dormant() {
            summary.limited = Some(LimitStop {
                resets_at: waits_for,
                scheduled: true,
                credits: back.credits,
            });
        }
        let plan = crate::accounts::plan(back.agent);
        let said = WbEvent::notice(match waits_for {
            Some(_) => {
                format!("Your organization's key didn't pay for this. The session waits for your {plan} plan.")
            }
            None => format!("Your {plan} plan pays again."),
        });
        store.save_payer(&record, None, &said)?
    };
    payer_saved(workbench, thread_id, stored);
    Ok(())
}

pub(crate) fn payer_saved(workbench: &Workbench, thread_id: &str, stored: crate::event::StoredEvent) {
    if workbench.shown(thread_id) {
        workbench.inner.host.emit(Emit::Event(stored));
    }
    workbench.emit_tree(thread_id);
}

/// The running agent was started for another payer than the session has now.
pub(crate) fn other_payer(summary: &ThreadSummary, live: &Live) -> bool {
    live.via != summary.via
}

#[cfg(test)]
#[path = "plan_then_key_tests.rs"]
pub(crate) mod tests;
