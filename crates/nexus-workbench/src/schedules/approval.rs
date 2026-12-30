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

use super::local_triggers::CronAt;
#[cfg(doc)]
use super::local_triggers::LocalTrigger;
use super::{Overlap, Schedule, ScheduleView, TurnedOn, TurnedOnFrom, When};
pub use trigger::{of_trigger, trigger_card};

/// An agent's cron schedule: a local bot's trigger, approved and checked ([`trigger`]).
#[path = "approval_trigger.rs"]
pub mod trigger;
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

/// What the person approves when they turn a schedule on: everything its card shows, except the next run. For a
/// local bot's trigger, also everything that runs: the trigger's whole write ([`LocalTrigger::spec`]) and its bot's
/// config ([`LocalTrigger::bot_config`]), kept when the person turns it on ([`trigger`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
    repo: Option<String>,
    when: When,
    max_runs_per_day: u32,
    catch_up: bool,
    webhook: bool,
    /// Runs beside a run still working ([`Overlap::Allow`]) or a longer time limit loosen what the person approved.
    overlap: Overlap,
    timeout_minutes: Option<u32>,
    /// A local bot's trigger: its cron line and IANA zone, which say when it runs (`when` is unused then).
    #[serde(default)]
    cron: Option<CronAt>,
    /// A local bot's trigger: its whole write but `enabled` (report target, notify, overlap, senders, the exact
    /// catch-up and the rest).
    #[serde(default)]
    spec: Option<String>,
    /// A local bot's trigger: its bot's config digest.
    #[serde(default)]
    bot_config: Option<String>,
}

impl Approved {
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
            repo: schedule.repo.clone(),
            when: schedule.when.clone(),
            max_runs_per_day: schedule.max_runs_per_day,
            catch_up: schedule.catch_up,
            webhook: schedule.webhook,
            overlap: schedule.overlap,
            timeout_minutes: schedule.timeout_minutes,
            cron: None,
            spec: None,
            bot_config: None,
        }
    }
}

/// An agent's save of `previous` as `saved`, which [`Schedule::build`] made off: it stays on only when `previous` was
/// on and nothing the person approved changed.
pub fn keep_approval<Tz: TimeZone>(previous: &Schedule, saved: &mut Schedule, now: i64, tz: &Tz) {
    if previous.enabled && Approved::of(previous) == Approved::of(saved) {
        saved.enabled = true;
        saved.turned_on = previous.turned_on.clone();
        saved.queued = previous.queued.clone();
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
    /// The repository each run's worktree comes from, in a project that is a folder of repositories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub when: When,
    /// The first run once it is on (epoch milliseconds). None: it runs only when started.
    pub next_run_at: Option<i64>,
    /// That run in the time zone the schedule runs in: "Mon 2 Nov 2026, 09:00 (America/Sao_Paulo, UTC-03:00)".
    pub next_run: Option<String>,
    pub max_runs_per_day: u32,
    pub catch_up: bool,
    pub webhook: bool,
    #[serde(default)]
    pub overlap: Overlap,
    #[serde(default)]
    pub timeout_minutes: Option<u32>,
    /// A local bot's trigger: its cron line and IANA zone, which say when it runs (`when` is unused then). Its
    /// `next_run` is in that zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron: Option<CronAt>,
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
        repo: schedule.repo.clone(),
        when: schedule.when.clone(),
        next_run_at,
        next_run: next_run_at.and_then(|at| local_label(at, tz, zone)),
        max_runs_per_day: schedule.max_runs_per_day,
        catch_up: schedule.catch_up,
        webhook: schedule.webhook,
        overlap: schedule.overlap,
        timeout_minutes: schedule.timeout_minutes,
        cron: None,
    }
}

/// "Mon 2 Nov 2026, 09:00 (America/Sao_Paulo, UTC-03:00)", or without the name when the zone has none.
fn local_label<Tz: TimeZone>(at: i64, tz: &Tz, zone: &str) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let time = tz.timestamp_millis_opt(at).single()?;
    Some(label(&time, zone))
}

/// `time` as a card says it, with zone `zone`'s name and its offset then.
fn label<Tz: TimeZone>(time: &chrono::DateTime<Tz>, zone: &str) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let offset = time.format("UTC%:z");
    let zone = match zone.trim() {
        "" => offset.to_string(),
        name => format!("{name}, {offset}"),
    };
    format!("{} ({zone})", time.format("%a %-d %b %Y, %H:%M"))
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
        if let Some((bot_id, trigger_id)) = super::local_triggers::parse_reference(id) {
            return trigger::request_trigger_enable(self, caller, &record.summary.project_id, bot_id, trigger_id).await;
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
            .filter(|(owner, _)| self.in_scope(owner))
            .ok_or_else(|| super::GONE.to_string())?;
        if schedule.moved.is_some() {
            return Err("That schedule moved to a bot. It stays off here.".into());
        }
        if Approved::of(&schedule) != *approved {
            return Err("The schedule changed after the card showed it, so it stays off. Ask again.".into());
        }
        if !schedule.enabled {
            schedule.enabled = true;
            schedule.kept_by = self.inner.host.session_choice_identity();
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
