//! The person's approval before an agent's schedule runs. An agent's schedule starts off (`schedule_session`). Only
//! the person turns it on: in Settings, or with Turn on on the card that `request_schedule_enable` shows in the calling
//! session. The card is a confirm card of the app actions (`crate::app_actions`' `confirm`), so a restart forgets it and
//! nothing the person never saw turns on.
//!
//! No tool, app action or message turns a schedule on for an agent: text in the conversation can be injected, a click
//! on the card cannot. The card turns on only the schedule it showed ([`Approved`]): a schedule that changed after the
//! card appeared stays off. An agent's change to what the person approved turns the schedule off again
//! ([`keep_approval`]). After Not now, no agent asks about the same schedule again for [`NOT_NOW_MS`], unless it
//! changed: the person can still turn it on in Settings › Schedules.
//!
//! An agent's cron schedule is a local bot's trigger ([`super::local_triggers`]), and the same card covers it: it
//! shows the cron line and its IANA zone, the snapshot the person approves holds them, and Turn on turns on only the
//! trigger as the card showed it.

use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::local_triggers::{self, CronAt, LocalTrigger};
use super::{Schedule, ScheduleView, TurnedOn, TurnedOnFrom, When};
use crate::Workbench;
use crate::event::{Effort, PermissionMode, SessionAgent, Via};
use crate::linked::{OrchCode, OrchError};

/// The id the card's request carries (`ActionRequest::action`). It is not in the app action catalog: no
/// `do_app_action` call reaches it.
pub const ACTION: &str = "schedule.enable";

const REVIEW_ENABLE: &str = "A review session can't ask to turn schedules on.";

/// How long Not now holds: until then no agent asks again about the same schedule, unless the schedule changed.
pub const NOT_NOW_MS: i64 = 60 * 60_000;

/// What the agent hears after Not now.
pub const NOT_NOW: &str = "The person chose Not now. The schedule stays off and listed in Settings › Schedules, \
                           where the person can turn it on. Don't ask again unless they say so.";

/// The refusal while Not now holds.
const ASKED_ALREADY: &str = "The person chose Not now for this schedule less than an hour ago. Don't ask again: the \
                             person can turn it on in Settings › Schedules.";

/// What the person approves when they turn a schedule on: everything its card shows, except the next run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approved {
    project_id: String,
    title: String,
    prompt: String,
    agent: SessionAgent,
    model: Option<String>,
    permission_mode: PermissionMode,
    effort: Option<Effort>,
    via: Via,
    worktree: bool,
    when: When,
    max_runs_per_day: u32,
    catch_up: bool,
    webhook: bool,
    /// A local bot's trigger: its cron line and IANA zone, which say when it runs (`when` is unused then).
    cron: Option<CronAt>,
}

impl Approved {
    /// A local bot's trigger as its card shows it ([`trigger_card`]); None when its bot or filter does not say what a
    /// run starts, or it is not a cron schedule.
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
            max_runs_per_day: trigger.max_runs_per_day.unwrap_or(super::DEFAULT_RUNS_PER_DAY),
            catch_up: trigger.catch_up,
            webhook: false,
            cron: Some(trigger.cron.clone()?),
        })
    }

    pub fn of(schedule: &Schedule) -> Approved {
        Approved {
            project_id: schedule.project_id.clone(),
            title: schedule.title.clone(),
            prompt: schedule.prompt.clone(),
            agent: schedule.agent,
            model: schedule.model.clone(),
            permission_mode: schedule.permission_mode,
            effort: schedule.effort,
            via: schedule.via,
            worktree: schedule.worktree,
            when: schedule.when.clone(),
            max_runs_per_day: schedule.max_runs_per_day,
            catch_up: schedule.catch_up,
            webhook: schedule.webhook,
            cron: None,
        }
    }
}

/// An agent's save of `previous` as `saved`, which [`Schedule::build`] made off: it stays on only when `previous` was
/// on and nothing the person approved changed.
pub fn keep_approval<Tz: TimeZone>(previous: &Schedule, saved: &mut Schedule, now: i64, tz: &Tz) {
    if previous.enabled && Approved::of(previous) == Approved::of(saved) {
        saved.enabled = true;
        saved.turned_on = previous.turned_on.clone();
        saved.next_run_at = saved.next(now, tz);
    }
}

/// What the card asks about: the whole schedule as it would run. The window shows its labels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleCard {
    pub schedule_id: String,
    pub title: String,
    pub prompt: String,
    pub agent: SessionAgent,
    pub via: Via,
    pub model: Option<String>,
    pub permission_mode: PermissionMode,
    pub worktree: bool,
    pub when: When,
    /// The first run once it is on (epoch milliseconds). None: it runs only when started.
    pub next_run_at: Option<i64>,
    /// That run in the time zone the schedule runs in: "Mon 2 Nov 2026, 09:00 (America/Sao_Paulo, UTC-03:00)".
    pub next_run: Option<String>,
    pub max_runs_per_day: u32,
    pub catch_up: bool,
    pub webhook: bool,
    /// A local bot's trigger: its cron line and IANA zone, which say when it runs (`when` is unused then). Its
    /// `next_run` is in that zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron: Option<CronAt>,
}

/// The card for a local bot's cron trigger at `now`: its next run in the trigger's own zone. None when the trigger
/// is not one an agent's card can show ([`Approved::of_trigger`]).
pub fn trigger_card(trigger: &LocalTrigger, now: i64) -> Option<ScheduleCard> {
    let session = trigger.session()?;
    let cron = trigger.cron.clone()?;
    let next = chrono::DateTime::from_timestamp_millis(now).and_then(|now| cron.next_runs(now, 1).into_iter().next());
    let tz = nexus_cron::zone(&cron.timezone).ok()?;
    let next_run_at = next.as_ref().map(|at| at.timestamp_millis());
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
        next_run_at,
        next_run: next_run_at.and_then(|at| local_label(at, &tz, &cron.timezone)),
        max_runs_per_day: trigger.max_runs_per_day.unwrap_or(super::DEFAULT_RUNS_PER_DAY),
        catch_up: trigger.catch_up,
        webhook: false,
        cron: Some(cron),
    })
}

impl ScheduleCard {
    /// The card as `ActionRequest::schedule` carries it: `nexus-session-types` does not know the schedule types.
    pub fn to_value(&self) -> Result<Value, OrchError> {
        serde_json::to_value(self).map_err(|error| OrchError::new(OrchCode::Failed, error.to_string()))
    }

    /// The schedule an [`ACTION`] card shows, from its request. None for any other card.
    pub fn of(request: &crate::app_actions::ActionRequest) -> Option<ScheduleCard> {
        let value = request.schedule.as_deref()?;
        serde_json::from_value(value.clone()).ok()
    }
}

/// The card for `schedule` at `now`, in `tz` (named `zone`).
pub fn card<Tz: TimeZone>(schedule: &Schedule, now: i64, tz: &Tz, zone: &str) -> ScheduleCard
where
    Tz::Offset: std::fmt::Display,
{
    let next_run_at = super::when::next_after(&schedule.when, schedule.anchor, now, tz);
    ScheduleCard {
        schedule_id: schedule.id.clone(),
        title: schedule.title.clone(),
        prompt: schedule.prompt.clone(),
        agent: schedule.agent,
        via: schedule.via,
        model: schedule.model.clone(),
        permission_mode: schedule.permission_mode,
        worktree: schedule.worktree,
        when: schedule.when.clone(),
        next_run_at,
        next_run: next_run_at.and_then(|at| local_label(at, tz, zone)),
        max_runs_per_day: schedule.max_runs_per_day,
        catch_up: schedule.catch_up,
        webhook: schedule.webhook,
        cron: None,
    }
}

/// "Mon 2 Nov 2026, 09:00 (America/Sao_Paulo, UTC-03:00)", or without the name when the zone has none.
fn local_label<Tz: TimeZone>(at: i64, tz: &Tz, zone: &str) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let time = tz.timestamp_millis_opt(at).single()?;
    let offset = time.format("UTC%:z");
    let zone = match zone.trim() {
        "" => offset.to_string(),
        name => format!("{name}, {offset}"),
    };
    Some(format!("{} ({zone})", time.format("%a %-d %b %Y, %H:%M")))
}

/// This computer's time zone, by its IANA name; empty when the system does not say.
fn zone_name() -> String {
    iana_time_zone::get_timezone().unwrap_or_default()
}

impl Workbench {
    /// `request_schedule_enable`: shows the person a card in the calling session that asks to turn schedule `id` on.
    /// The answer is `pending` with the card's request id, or `enabled` when it is on already. Only the person's Turn
    /// on turns it on ([`Self::answer_app_action`]). The caller must be allowed to schedule: no review session, no
    /// Plan mode, and the schedule must be on its project.
    pub(crate) async fn request_schedule_enable(&self, caller: &str, id: &str) -> Result<Value, OrchError> {
        let record = self.schedule_caller(caller)?;
        self.caller_trusted(&record)?.require_free(REVIEW_ENABLE)?;
        self.check_plan_mutation(&record, "turn schedules on")?;
        if let Some((bot_id, trigger_id)) = local_triggers::parse_reference(id) {
            return self
                .request_trigger_enable(caller, &record.summary.project_id, bot_id, trigger_id)
                .await;
        }
        let schedule = self
            .schedule_in_scope(id)
            .ok()
            .filter(|schedule| schedule.project_id == record.summary.project_id)
            .ok_or_else(|| OrchError::new(OrchCode::BadInput, "No such schedule on this project."))?;
        if schedule.enabled {
            return Ok(json!({"schedule_id": id, "status": "enabled", "next_run_at": schedule.next_run_at}));
        }
        if schedule.moved.is_some() {
            return Err(OrchError::new(
                OrchCode::BadInput,
                "That schedule moved to a bot. It stays off here.",
            ));
        }
        let approved = Approved::of(&schedule);
        if self.chose_not_now(id, &approved) {
            return Err(OrchError::new(OrchCode::Declined, ASKED_ALREADY));
        }
        let now = self.config().schedule_clock.now();
        let card = card(&schedule, now, &Local, &zone_name());
        let request = self.ask_schedule_enable(caller, approved, card)?;
        Ok(json!({
            "schedule_id": id,
            "status": "pending",
            "request": request,
            "next": "The person answers on a card in this session: Turn on or Not now. End your turn: the answer \
                     arrives as a message. Until then the schedule stays off.",
        }))
    }

    /// [`Self::request_schedule_enable`] for a local bot's cron trigger on project `project`: its card shows the cron
    /// line and its zone, and the snapshot the person approves holds them ([`Approved::of_trigger`]).
    async fn request_trigger_enable(
        &self,
        caller: &str,
        project: &str,
        bot_id: &str,
        trigger_id: &str,
    ) -> Result<Value, OrchError> {
        let missing = || OrchError::new(OrchCode::BadInput, "No such schedule on this project.");
        let gateway = self.local_bots_gateway().await.ok_or_else(missing)?;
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
        let (Some(approved), Some(card)) = (Approved::of_trigger(&trigger), trigger_card(&trigger, now)) else {
            return Err(OrchError::new(
                OrchCode::BadInput,
                "That trigger is not a cron schedule an agent can ask about. The person can turn it on on its bot's page.",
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

    /// The person's Turn on for a local bot's trigger: it turns on, if it is still the one the card showed
    /// (`approved`). Answers its next run, when it has one.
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
        if Approved::of_trigger(&trigger).as_ref() != Some(approved) {
            return Err("The schedule changed after the card showed it, so it stays off. Ask again.".into());
        }
        if !trigger.enabled {
            let body = serde_json::to_value(trigger.on_request()).map_err(|error| error.to_string())?;
            gateway
                .put(&nexus_client::bot_triggers::trigger(bot_id, trigger_id), body)
                .await
                .map_err(|error| format!("Nexus could not turn it on: {error}"))?;
        }
        let now = chrono::DateTime::from_timestamp_millis(self.config().schedule_clock.now());
        Ok(trigger
            .cron
            .as_ref()
            .zip(now)
            .and_then(|(cron, now)| cron.next_runs(now, 1).first().map(|at| at.timestamp_millis())))
    }

    /// The person's Turn on for the card session `session` showed: schedule `id` turns on, if it is still the one
    /// the card showed (`approved`).
    pub(crate) fn turn_on_from_card(
        &self,
        session: &str,
        id: &str,
        approved: &Approved,
    ) -> crate::Result<ScheduleView> {
        let now = self.config().schedule_clock.now();
        let store = self.store();
        let (scope, mut schedule) = store
            .schedule(id)?
            .filter(|(scope, _)| self.in_scope(scope))
            .ok_or_else(|| "That schedule no longer exists.".to_string())?;
        if schedule.moved.is_some() {
            return Err("That schedule moved to a bot. It stays off here.".into());
        }
        if Approved::of(&schedule) != *approved {
            return Err("The schedule changed after the card showed it, so it stays off. Ask again.".into());
        }
        if !schedule.enabled {
            schedule.enabled = true;
            schedule.next_run_at = schedule.next(now, &Local);
            schedule.turned_on = Some(TurnedOn {
                at: now,
                from: TurnedOnFrom::Card,
                session: Some(session.to_string()),
            });
            store.save_schedule(&scope, &schedule)?;
        }
        drop(store);
        Ok(self.schedule_view(schedule))
    }
}

#[cfg(test)]
#[path = "approval_tests.rs"]
mod tests;
