//! An agent's cron schedule is a local bot's trigger. The person's approval binds to what runs, not only to what the
//! card shows:
//!
//! - The snapshot ([`of_trigger`]) holds the card's facts, the trigger's whole write but its switch (prompt, schedule,
//!   filter, report target, notify, overlap, the exact catch-up, the senders, the daily cap: [`LocalTrigger::spec`]),
//!   and a digest of its bot's config ([`LocalTrigger::bot_config`]).
//! - Turn on reads the trigger and its bot again, compares them with the snapshot, keeps the snapshot in the store
//!   (`approved_bot_triggers`), and only then sends `enabled: true`, with the trigger's fields as read. Gateway has no
//!   `If-Match` or version on triggers, so a change between that read and the write is possible. The runner closes it:
//! - Before a run of an agent's trigger starts ([`Workbench::run_as_approved`]), the local runner reads the trigger and
//!   its bot again. With no kept approval, or one that no longer matches, the run starts nothing, the trigger is
//!   turned off, and the approval is forgotten.
//!
//! An agent's trigger is one whose `filter.workbench.createdBy` names a session. The person's own triggers, and an
//! agent's the person turned on in the bot's page (`adoptedFrom`), are the person's: the runner does not check them.

use serde_json::{Value, json};

use super::{ASKED_ALREADY, Approved, ScheduleCard, label};
use crate::Workbench;
use crate::linked::{OrchCode, OrchError};
use crate::schedules::local_triggers::{self, Crons, LocalTrigger};
use crate::schedules::{DEFAULT_RUNS_PER_DAY, When};

/// A local bot's cron trigger as the person approves it (module docs); None when its bot or filter does not say what
/// a run starts, or it is not a cron schedule.
pub fn of_trigger(trigger: &LocalTrigger) -> Option<Approved> {
    let session = trigger.session()?;
    Some(Approved {
        project_id: session.project_id,
        title: trigger.bot_name.clone(),
        prompt: trigger.prompt.clone(),
        agent: session.agent,
        model: session.model,
        permission_mode: session.permission_mode,
        effort: session.effort,
        via: session.via,
        worktree: session.worktree.is_some(),
        when: When::Manual,
        max_runs_per_day: trigger.max_runs_per_day.unwrap_or(DEFAULT_RUNS_PER_DAY),
        catch_up: trigger.catch_up,
        webhook: false,
        cron: Some(trigger.cron.clone()?),
        spec: Some(trigger.spec()),
        bot_config: Some(trigger.bot_config()),
    })
}

/// The card for a local bot's cron trigger at `now` (epoch milliseconds): its next run in the trigger's own zone.
/// None when the trigger is not one an agent's card can show ([`of_trigger`]).
pub fn trigger_card(trigger: &LocalTrigger, now: i64, crons: &dyn Crons) -> Option<ScheduleCard> {
    let session = trigger.session()?;
    let cron = trigger.cron.clone()?;
    let next =
        chrono::DateTime::from_timestamp_millis(now).and_then(|now| crons.next_runs(&cron, now, 1).into_iter().next());
    Some(ScheduleCard {
        schedule_id: trigger.id.clone(),
        title: trigger.bot_name.clone(),
        prompt: trigger.prompt.clone(),
        agent: session.agent,
        via: session.via,
        model: session.model,
        permission_mode: session.permission_mode,
        worktree: session.worktree.is_some(),
        when: When::Manual,
        next_run_at: next.as_ref().map(|at| at.timestamp_millis()),
        next_run: next.as_ref().map(|at| label(at, &cron.timezone)),
        max_runs_per_day: trigger.max_runs_per_day.unwrap_or(DEFAULT_RUNS_PER_DAY),
        catch_up: trigger.catch_up,
        webhook: false,
        cron: Some(cron),
    })
}

/// Why a changed trigger stays off.
const CHANGED: &str = "The schedule or its bot changed after the card showed it, so it stays off. Ask again.";

impl Workbench {
    /// `request_schedule_enable` for a local bot's cron trigger on project `project`: its card shows the cron line and
    /// its zone, and the snapshot binds to what runs ([`of_trigger`]).
    pub(super) async fn request_trigger_enable(
        &self,
        caller: &str,
        project: &str,
        bot_id: &str,
        trigger_id: &str,
    ) -> Result<Value, OrchError> {
        let missing = || OrchError::new(OrchCode::BadInput, "No such schedule on this project.");
        let gateway = self.local_bots_gateway().await.ok_or_else(missing)?;
        let crons = self.inner.host.crons().ok_or_else(missing)?;
        let trigger = local_triggers::find_with(local_triggers::client_get(&gateway), bot_id, trigger_id)
            .await
            .ok()
            .filter(|trigger| trigger.project_id.as_deref() == Some(project))
            .ok_or_else(missing)?;
        let id = trigger.id.clone();
        if trigger.enabled {
            return Ok(json!({"schedule_id": id, "status": "enabled"}));
        }
        let now = self.config().schedule_clock.now();
        let (Some(approved), Some(card)) = (of_trigger(&trigger), trigger_card(&trigger, now, crons.as_ref())) else {
            return Err(OrchError::new(
                OrchCode::BadInput,
                "That trigger is not a cron schedule an agent can ask about. The person can turn it on on its bot's \
                 page.",
            ));
        };
        if self.chose_not_now(&id, &approved) {
            return Err(OrchError::new(OrchCode::Declined, ASKED_ALREADY));
        }
        let request = self.ask_schedule_enable(caller, approved, card)?;
        Ok(json!({
            "schedule_id": id,
            "status": "pending",
            "request": request,
            "next": "The person answers on a card in this session: Turn on or Not now. End your turn: the answer \
                     arrives as a message. Until then the schedule stays off.",
        }))
    }

    /// The person's Turn on for a local bot's trigger (module docs): it turns on only while the trigger and its bot
    /// are still what the card showed (`approved`), and the approval is kept for the runner. Answers its next run.
    pub(crate) async fn turn_on_trigger_from_card(
        &self,
        bot_id: &str,
        trigger_id: &str,
        approved: &Approved,
    ) -> crate::Result<Option<i64>> {
        let gateway = self
            .inner
            .host
            .bots_gateway()
            .ok_or("Nexus is signed out, so the schedule stays off.")?;
        let trigger = local_triggers::find_with(local_triggers::client_get(&gateway), bot_id, trigger_id).await?;
        if of_trigger(&trigger).as_ref() != Some(approved) {
            return Err(CHANGED.into());
        }
        let scope = self.config().scope;
        self.store().approve_trigger(&scope, &trigger.id, approved)?;
        if !trigger.enabled {
            let path = nexus_client::bot_triggers::trigger(bot_id, trigger_id);
            if let Err(error) = gateway.put(&path, trigger.write_body(true)).await {
                self.forget_trigger_approval(&trigger.id);
                return Err(format!("Nexus could not turn it on: {error}"));
            }
        }
        let now = chrono::DateTime::from_timestamp_millis(self.config().schedule_clock.now());
        Ok(trigger
            .cron
            .as_ref()
            .zip(now)
            .zip(self.inner.host.crons())
            .and_then(|((cron, now), crons)| crons.next_runs(cron, now, 1).first().map(|at| at.timestamp_millis())))
    }

    fn forget_trigger_approval(&self, trigger_ref: &str) {
        if let Err(error) = self.store().forget_approved_trigger(trigger_ref) {
            eprintln!("nexus-workbench: {trigger_ref}: {error}");
        }
    }

    /// Whether a claimed run of trigger `trigger_id` of bot `bot_id` may start (module docs). An agent's trigger runs
    /// only as the person approved it: else it is turned off, its approval forgotten, and the error says why.
    pub(crate) async fn run_as_approved(
        &self,
        gateway: &nexus_client::Client,
        bot_id: &str,
        trigger_id: &str,
    ) -> Result<(), String> {
        let trigger = local_triggers::find_with(local_triggers::client_get(gateway), bot_id, trigger_id).await?;
        if trigger.created_by.is_none() || trigger.adopted {
            return Ok(());
        }
        let scope = self.config().scope;
        let kept = self.store().approved_trigger(&scope, &trigger.id)?;
        let why = match kept {
            None => "the person never turned this agent's schedule on, so it does not run",
            Some(kept) if of_trigger(&trigger).as_ref() != Some(&kept) => {
                "this agent's schedule or its bot changed after the person turned it on, so it does not run"
            }
            Some(_) => return Ok(()),
        };
        self.forget_trigger_approval(&trigger.id);
        let path = nexus_client::bot_triggers::trigger(bot_id, trigger_id);
        if let Err(error) = gateway.put(&path, trigger.write_body(false)).await {
            eprintln!("nexus-workbench: {}: turning it off: {error}", trigger.id);
        }
        Err(format!("{why}. Nexus turned it off: the person can turn it on again."))
    }
}
