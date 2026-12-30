//! Workbench schedules become local bots' triggers, behind `NEXUS_BOTS` and its own opt-in,
//! `NEXUS_BOTS_MOVE_SCHEDULES` ([`enabled_by_env`]), both off by default.
//!
//! Each schedule becomes one personal bot that runs `local` (on this computer, through the app), with one trigger.
//! The schedule stays on this computer, turned off, with a [`Moved`] marker naming its bot, so nothing runs twice. A
//! schedule whose webhook is on stays as it is: its webhook listens on `127.0.0.1`, and a bot's `webhook` trigger is an
//! untrusted event from outside, so it is never moved.
//!
//! What maps:
//!
//! - `Interval` and `Weekly` become a `time` trigger: `everySeconds`, or a `cron` line in this computer's time zone
//!   (`0` is Sunday in both). `Manual` becomes a `manual` trigger.
//! - `catch_up` becomes `catchUp`: `latest`, or `none`.
//! - `max_runs_per_day` becomes the trigger's `maxRunsPerDay`.
//! - The agent and model become the bot's. What a local run needs and a bot does not hold (the project, a new
//!   worktree and its repository, the permission mode, the effort and how it is paid) rides in the trigger's `filter`, under `workbench`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Schedule, When};
use crate::Workbench;
use crate::event::SessionAgent;

/// Whether the move is asked for: `NEXUS_BOTS_MOVE_SCHEDULES` is `on`, `1` or `true`.
pub fn enabled_by_env() -> bool {
    std::env::var("NEXUS_BOTS_MOVE_SCHEDULES")
        .is_ok_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "on" | "1" | "true"))
}

/// The marker a moved schedule keeps: the bot and the trigger it became, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub bot_id: String,
    pub trigger_id: String,
    pub at: i64,
}

/// What one pass moved, and what it left and why.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MoveReport {
    pub moved: Vec<String>,
    /// The schedule's id and why it stays.
    pub kept: Vec<(String, String)>,
}

#[cfg(feature = "muse")]
pub(crate) const MUSE_BOT_REFUSAL: &str = "Muse Code cannot run bots in this version of Nexus.";

/// The agent id Gateway names `agent` by.
pub fn agent_id(agent: SessionAgent) -> Option<&'static str> {
    Some(match agent {
        SessionAgent::Acp => return None,
        SessionAgent::Claude => "claude-code",
        SessionAgent::Codex => "codex",
        SessionAgent::Nexus => "nexus",
        SessionAgent::Antigravity => "antigravity",
        #[cfg(feature = "opencode")]
        SessionAgent::Opencode => "opencode",
        #[cfg(feature = "grok")]
        SessionAgent::Grok => "grok",
        #[cfg(feature = "copilot")]
        SessionAgent::Copilot => "copilot",
        #[cfg(feature = "vibe")]
        SessionAgent::Vibe => "vibe",
        #[cfg(feature = "muse")]
        SessionAgent::Muse => return None,
    })
}

/// The new bot's body: a personal bot that runs `local`, paused when the schedule was off.
pub fn bot_body(schedule: &Schedule) -> Option<Value> {
    let mut body = json!({
        "name": schedule.title,
        "job": schedule.prompt,
        "ownerKind": "person",
        "agent": agent_id(schedule.agent)?,
        "runsOn": "local",
        "pays": if schedule.via == crate::event::Via::Subscription { "plan" } else { "credits" },
    });
    if let Some(model) = &schedule.model {
        body["model"] = json!(model);
    }
    Some(body)
}

fn body_to_move(schedule: &Schedule) -> Result<Value, &'static str> {
    bot_body(schedule).ok_or(match schedule.agent {
        #[cfg(feature = "muse")]
        SessionAgent::Muse => MUSE_BOT_REFUSAL,
        _ => crate::local_acp::LOCAL_ONLY,
    })
}

/// What a local run needs and the bot does not hold: the trigger's `filter.workbench`. `createdBy` names the session
/// whose agent added it, while it waits for the person (the runner checks it against the person's approval,
/// `approval::trigger`); `adoptedFrom` names it once the person turned it on here. The person's own has neither.
fn workbench_filter(schedule: &Schedule) -> Value {
    let mut workbench = json!({
        "scheduleId": schedule.id,
        "projectId": schedule.project_id,
        "worktree": schedule.worktree,
        "repo": schedule.repo,
        "permissionMode": schedule.permission_mode,
        "effort": schedule.effort,
        "via": schedule.via,
    });
    if let Some(created_by) = &schedule.created_by {
        let key = if schedule.enabled { "adoptedFrom" } else { "createdBy" };
        workbench[key] = json!(created_by);
    }
    workbench
}

/// The trigger's body, in time zone `timezone` (an IANA name).
pub fn trigger_body(schedule: &Schedule, timezone: &str) -> Value {
    let mut body = json!({
        "prompt": schedule.prompt,
        "maxRunsPerDay": schedule.max_runs_per_day,
        "filter": { "workbench": workbench_filter(schedule) },
        "enabled": schedule.enabled,
    });
    let every = |schedule: Value| json!({ "kind": "time", "schedule": schedule });
    let timing = match &schedule.when {
        When::Interval { minutes } => every(json!({ "everySeconds": minutes * 60, "timezone": timezone })),
        When::Weekly { days, minute } => {
            let days = days.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
            let cron = format!("{} {} * * {days}", minute % 60, minute / 60);
            every(json!({ "cron": cron, "timezone": timezone }))
        }
        When::Manual => json!({ "kind": "manual" }),
    };
    for (key, value) in timing.as_object().into_iter().flatten() {
        body[key] = value.clone();
    }
    if body["kind"] == "time" {
        body["catchUp"] = json!(if schedule.catch_up { "latest" } else { "none" });
    }
    body
}

/// An agent's cron schedule as a trigger: `cron` in its own zone, off until the person turns it on. `schedule` holds
/// the rest, checked as a Workbench schedule is; it is never saved as one, so `filter.workbench` names no schedule.
pub fn cron_trigger_body(schedule: &Schedule, cron: &super::local_triggers::CronAt) -> Value {
    let mut workbench = workbench_filter(schedule);
    if let Some(filter) = workbench.as_object_mut() {
        filter.remove("scheduleId");
    }
    json!({
        "kind": "time",
        "schedule": { "cron": cron.line, "timezone": cron.timezone },
        "prompt": schedule.prompt,
        "maxRunsPerDay": schedule.max_runs_per_day,
        "catchUp": if schedule.catch_up { "latest" } else { "none" },
        "overlap": match schedule.overlap {
            super::Overlap::Skip => "skip",
            super::Overlap::Queue => "queue_one",
            super::Overlap::Allow => "allow",
        },
        "filter": { "workbench": workbench },
        "enabled": false,
    })
}

/// This computer's time zone, as an IANA name; UTC when it can't be read. Settings › Schedules names it beside a time.
pub fn local_timezone() -> String {
    iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into())
}

/// Whether schedule `moving` still takes the marker of the bot just made for it, as the store holds it now
/// (`current`). One deleted or turned on or off while its bot was made does not: its bot is deleted again, so no bot
/// runs that no schedule lists.
fn still_moves(current: Option<&Schedule>, moving: &Schedule) -> Result<(), String> {
    match current {
        None => Err("it was deleted while it moved".into()),
        Some(current) if current.moved.is_some() => Err("it moved already".into()),
        Some(current) if current.enabled != moving.enabled => Err("it was turned on or off while it moved".into()),
        Some(_) => Ok(()),
    }
}

fn id_of(answer: &Value) -> Option<String> {
    answer["id"].as_str().filter(|id| !id.is_empty()).map(str::to_string)
}

impl Workbench {
    /// Moves the signed-in organization's schedules to local bots through `gateway` (module docs). A schedule already
    /// moved, or with its webhook on, is left. A bot whose trigger is refused is deleted again, and its schedule
    /// stays as it was.
    pub async fn move_schedules_to_bots(&self, gateway: &nexus_client::Client) -> MoveReport {
        let mut report = MoveReport::default();
        let scope = self.config().scope;
        let schedules = match self.store().schedules(&scope) {
            Ok(schedules) => schedules,
            Err(error) => {
                eprintln!("nexus-workbench: schedules to bots: {error}");
                return report;
            }
        };
        let timezone = local_timezone();
        for (_, listed) in schedules {
            // Read it again just before its bot is made: one deleted, turned off or changed since the list was read
            // moves as it is now, or not at all.
            let Some((owner, schedule)) = self
                .store()
                .schedule(&listed.id)
                .ok()
                .flatten()
                .filter(|(at, _)| at.scope() == scope)
            else {
                continue;
            };
            if schedule.moved.is_some() || self.schedule_waits(&owner, &schedule) {
                continue;
            }
            if schedule.webhook {
                report
                    .kept
                    .push((schedule.id.clone(), "its webhook listens on this computer only".into()));
                continue;
            }
            let body = match body_to_move(&schedule) {
                Ok(body) => body,
                Err(reason) => {
                    report.kept.push((schedule.id, reason.into()));
                    continue;
                }
            };
            let bot = match gateway.post(nexus_client::bots::BOTS, body).await {
                Ok(answer) => id_of(&answer),
                Err(error) => {
                    report
                        .kept
                        .push((schedule.id.clone(), format!("Gateway refused its bot: {error}")));
                    continue;
                }
            };
            let Some(bot) = bot else {
                report
                    .kept
                    .push((schedule.id.clone(), "Gateway answered no bot id".into()));
                continue;
            };
            let triggers = format!("{}/triggers", nexus_client::bots::one(&bot));
            let trigger = match gateway.post(&triggers, trigger_body(&schedule, &timezone)).await {
                Ok(answer) => id_of(&answer),
                Err(error) => {
                    let _ = gateway.delete(&nexus_client::bots::one(&bot)).await;
                    report
                        .kept
                        .push((schedule.id.clone(), format!("Gateway refused its trigger: {error}")));
                    continue;
                }
            };
            let Some(trigger) = trigger else {
                let _ = gateway.delete(&nexus_client::bots::one(&bot)).await;
                report
                    .kept
                    .push((schedule.id.clone(), "Gateway answered no trigger id".into()));
                continue;
            };
            // Read again under the store's lock: a save in between keeps its changes, and only the marker is added.
            // A schedule deleted or turned off meanwhile keeps no bot: a bot nobody lists would run unseen.
            let at = self.config().schedule_clock.now();
            let saved = {
                let store = self.store();
                let current = store
                    .schedule(&schedule.id)
                    .ok()
                    .flatten()
                    .filter(|(at, _)| at.scope() == scope)
                    .map(|(_, current)| current);
                match still_moves(current.as_ref(), &schedule).map(|()| current) {
                    Err(why) => Err(why),
                    Ok(None) => Err("it was deleted while it moved".to_string()),
                    Ok(Some(mut current)) => {
                        current.enabled = false;
                        current.next_run_at = None;
                        current.moved = Some(Moved {
                            bot_id: bot.clone(),
                            trigger_id: trigger,
                            at,
                        });
                        store
                            .save_schedule(&scope, &current)
                            .map_err(|error| format!("saving its marker: {error}"))
                    }
                }
            };
            match saved {
                Ok(()) => report.moved.push(schedule.id),
                Err(why) => {
                    if let Err(error) = gateway.delete(&nexus_client::bots::one(&bot)).await {
                        eprintln!(
                            "nexus-workbench: schedule {}: its bot {bot} stays: {error}",
                            schedule.id
                        );
                    }
                    report.kept.push((schedule.id, why));
                }
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{PermissionMode, Via};

    fn schedule(when: When) -> Schedule {
        Schedule {
            id: "s_1".into(),
            project_id: "p_1".into(),
            title: "Morning triage".into(),
            prompt: "Triage the new issues".into(),
            agent: SessionAgent::Claude,
            model: Some("opus".into()),
            permission_mode: PermissionMode::Default,
            effort: None,
            via: Via::Subscription,
            worktree: true,
            repo: None,
            when,
            enabled: true,
            max_runs_per_day: 12,
            catch_up: true,
            created_at: 0,
            created_by: None,
            anchor: 0,
            next_run_at: None,
            day: 0,
            runs_on_day: 0,
            runs: Vec::new(),
            webhook: false,
            moved: None,
            turned_on: None,
            kept_by: None,
            overlap: Default::default(),
            timeout_minutes: None,
            queued: None,
            active: Vec::new(),
            alerted_at: None,
            newer: false,
            extra: Default::default(),
        }
    }

    /// A schedule deleted, turned off or moved while its bot was made keeps no bot: one nobody lists would run.
    #[test]
    fn a_schedule_that_changed_while_its_bot_was_made_keeps_no_bot() {
        let moving = schedule(When::Interval { minutes: 30 });
        assert_eq!(still_moves(Some(&moving), &moving), Ok(()));
        assert!(still_moves(None, &moving).is_err(), "deleted meanwhile");
        let mut paused = moving.clone();
        paused.pause();
        assert!(still_moves(Some(&paused), &moving).is_err(), "turned off meanwhile");
        let mut moved = moving.clone();
        moved.moved = Some(Moved {
            bot_id: "bot_2".into(),
            trigger_id: "tr_2".into(),
            at: 0,
        });
        assert!(still_moves(Some(&moved), &moving).is_err(), "moved by another pass");
    }

    #[test]
    fn an_interval_is_every_seconds_and_catch_up_is_latest() {
        let body = trigger_body(&schedule(When::Interval { minutes: 30 }), "America/Sao_Paulo");
        assert_eq!(body["kind"], "time");
        assert_eq!(
            body["schedule"],
            json!({ "everySeconds": 1800, "timezone": "America/Sao_Paulo" })
        );
        assert_eq!(body["catchUp"], "latest");
        assert_eq!(body["maxRunsPerDay"], 12);
        assert_eq!(body["filter"]["workbench"]["projectId"], "p_1");
        assert_eq!(body["filter"]["workbench"]["worktree"], true);
    }

    #[test]
    fn weekly_is_a_cron_line_with_sunday_as_zero() {
        let mut moved = schedule(When::Weekly {
            days: vec![1, 4],
            minute: 9 * 60 + 5,
        });
        moved.catch_up = false;
        let body = trigger_body(&moved, "UTC");
        assert_eq!(body["schedule"]["cron"], "5 9 * * 1,4");
        assert_eq!(body["catchUp"], "none");
    }

    #[test]
    fn manual_is_a_manual_trigger_without_schedule_or_catch_up() {
        let body = trigger_body(&schedule(When::Manual), "UTC");
        assert_eq!(body["kind"], "manual");
        assert!(body.get("schedule").is_none());
        assert!(body.get("catchUp").is_none());
    }

    #[test]
    fn the_bot_is_personal_and_local_and_pays_as_the_schedule_did() {
        let body = bot_body(&schedule(When::Manual)).expect("built-in bot");
        assert_eq!(
            body,
            json!({
                "name": "Morning triage", "job": "Triage the new issues", "ownerKind": "person",
                "agent": "claude-code", "runsOn": "local", "pays": "plan", "model": "opus",
            })
        );
        let mut nexus = schedule(When::Manual);
        nexus.via = Via::Nexus;
        nexus.model = None;
        assert_eq!(bot_body(&nexus).expect("built-in bot")["pays"], "credits");
        assert!(bot_body(&nexus).expect("built-in bot").get("model").is_none());
    }

    #[cfg(feature = "muse")]
    #[test]
    fn a_muse_schedule_stays_a_schedule() {
        let mut schedule = schedule(When::Manual);
        schedule.agent = SessionAgent::Muse;
        schedule.permission_mode = PermissionMode::Auto;
        assert_eq!(
            body_to_move(&schedule),
            Err("Muse Code cannot run bots in this version of Nexus.")
        );
    }
}
