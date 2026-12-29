//! A plan at its usage limit: the session goes on with the organization's own provider key, and back on the plan at the
//! reset. The agent, its conversation and its model stay. Without a key, a known reset and a known model the session
//! waits for the reset, as [`crate::limit_stop::after`] set it.
//!
//! The new payer and the Continue it owes are saved in one write: the Continue as a scheduled stop that is due. So a
//! crash before it is sent leaves it to [`Workbench::continue_at_resets`], and whoever takes it first sends it once.

use serde::{Deserialize, Serialize};

use crate::event::{LimitStop, SessionAgent, ThreadSummary, Via, WbEvent};
use crate::limit_stop::resets_on;
use crate::{Emit, Live, RESET_GRACE_MS, Result, Workbench, driver, now_ms};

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
}

/// Whether Gateway or the maker refused the call itself (a budget, a missing key, a model the key has not), as Claude
/// Code reports it. A passing fault is not one: the same payer can take the turn again.
fn refused(error: &str) -> bool {
    error
        .split_once("API Error: ")
        .is_some_and(|(_, rest)| rest.starts_with('4') && !rest.starts_with("408") && !rest.starts_with("409"))
}

impl Workbench {
    /// The way back to the plan of a session that the organization's key pays for now.
    pub(crate) fn way_back(&self, summary: &ThreadSummary) -> Option<PlanBack> {
        let back = self.reader().plan_back(&summary.id).ok()??;
        (summary.via == Via::Nexus && summary.agent == back.agent).then_some(back)
    }

    /// Who pays for what the session starts, a subsession or a schedule: the plan it goes back to, never the key that
    /// stands in for it.
    pub(crate) fn lasting_payer(&self, summary: &ThreadSummary) -> (Via, Option<String>) {
        match self.way_back(summary) {
            Some(back) => (Via::Subscription, back.account),
            None => (summary.via, summary.account.clone()),
        }
    }

    /// After a turn that the plan refused, and that waits for the reset at `resets_at`: goes on with the organization's
    /// key when it has one. `ran`: the model of the refused turn.
    pub(crate) fn go_on_with_key(&self, thread_id: &str, resets_at: i64, ran: Option<String>) {
        let (this, id) = (self.clone(), thread_id.to_string());
        nexus_task::spawn(async move {
            let Ok(record) = this.record(&id) else { return };
            // Only an agent whose conversation goes on under another login.
            let keeps = Self::plan_accounts(&record.summary).is_some_and(|folders| folders.moves_running_session);
            if !keeps || this.shutting_down() || !this.inner.host.own_key_pays(record.summary.agent).await {
                return;
            }
            match this.pay_with_key(&id, resets_at, ran) {
                Ok(true) => this.continue_scheduled(&id).await,
                Ok(false) => {}
                // It still waits for the reset.
                Err(error) => eprintln!("nexus-workbench: {id}: {error}"),
            }
        });
    }

    fn pay_with_key(&self, thread_id: &str, resets_at: i64, ran: Option<String>) -> Result<bool> {
        let gate = self.settings_gate(thread_id);
        let _held = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let waits = LimitStop {
            resets_at: Some(resets_at),
            scheduled: true,
        };
        let stored = {
            let store = self.store();
            let Some(mut record) = store.thread(thread_id)? else {
                return Ok(false);
            };
            let summary = &mut record.summary;
            // The person wrote, turned the Continue off, archived it or changed the payer meanwhile.
            if resets_at <= now_ms()
                || summary.limited != Some(waits)
                || summary.via != Via::Subscription
                || summary.dormant()
            {
                return Ok(false);
            }
            let named = summary
                .model
                .clone()
                .filter(|model| !nexus_client::agents::is_auto_name(Some(model)))
                .or(ran);
            let (Some(named), true) = (named, store.keeps_plan_back()?) else {
                return Ok(false);
            };
            let back = PlanBack {
                resets_at,
                agent: summary.agent,
                account: summary.account.take(),
                // `save_payer` reads it in the same write.
                pinned: false,
                model: summary.model.replace(named.clone()),
                named,
                fast: summary.fast,
            };
            summary.via = Via::Nexus;
            summary.fast &= driver::fast_allowed(summary.agent, Via::Nexus);
            summary.limited = Some(LimitStop {
                resets_at: Some(now_ms()),
                scheduled: true,
            });
            let said = WbEvent::notice(format!(
                "Your {} plan is used up. Your organization's key pays until the plan resets {}.",
                crate::accounts::plan(back.agent),
                resets_on(resets_at, now_ms(), &chrono::Local)
            ));
            store.save_payer(&record, Some(&back), &said)?
        };
        self.payer_saved(thread_id, stored);
        Ok(true)
    }

    /// Before a message: a session whose plan has reset goes back on it. Not while its agent works.
    pub(crate) fn back_on_plan(&self, thread_id: &str, live: Option<&Live>) -> Result<()> {
        let summary = self.record(thread_id)?.summary;
        let due = |back: &PlanBack| now_ms() >= back.resets_at.saturating_add(RESET_GRACE_MS);
        if live.is_some_and(|live| !Self::between_turns(live)) || !self.way_back(&summary).as_ref().is_some_and(due) {
            return Ok(());
        }
        self.pay_with_plan(thread_id, None)
    }

    /// A turn or a start on the organization's key ended in `error`. When the key does not pay for it, the session waits
    /// for its plan, as it would without a key. Nothing is tried again.
    pub(crate) fn key_ended(&self, thread_id: &str, error: &str, started: bool) -> Result<()> {
        if started && !refused(error) {
            return Ok(());
        }
        let summary = self.record(thread_id)?.summary;
        match self.way_back(&summary) {
            Some(back) => self.pay_with_plan(thread_id, Some(back.resets_at)),
            None => Ok(()),
        }
    }

    /// The plan pays again, with the account and the model from before. `waits_for`: its limit has not reset, so the
    /// session continues by itself then.
    fn pay_with_plan(&self, thread_id: &str, waits_for: Option<i64>) -> Result<()> {
        let gate = self.settings_gate(thread_id);
        let _held = gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let stored = {
            let store = self.store();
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
        self.payer_saved(thread_id, stored);
        Ok(())
    }

    fn payer_saved(&self, thread_id: &str, stored: crate::event::StoredEvent) {
        if self.shown(thread_id) {
            self.inner.host.emit(Emit::Event(stored));
        }
        self.emit_tree(thread_id);
    }
}

/// The running agent was started for another payer than the session has now.
pub(crate) fn other_payer(summary: &ThreadSummary, live: &Live) -> bool {
    live.via != summary.via
}

#[cfg(test)]
#[path = "plan_then_key_tests.rs"]
mod tests;
