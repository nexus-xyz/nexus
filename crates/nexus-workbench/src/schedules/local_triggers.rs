//! Local bots' triggers, as Settings › Schedules and the agents' schedule tools see them. A schedule that moved to a
//! local bot ([`super::to_bots`]), or an agent's cron schedule ([`super::agents`]), runs as a `time` trigger of a
//! personal bot that runs `local`. Its cron line keeps an explicit IANA time zone, read with [`nexus_cron`].
//!
//! The person sees every such trigger, and can always turn one off or delete it: the list reads every local bot's
//! triggers, and Turn off and Delete act on the trigger itself, on Gateway. No call here turns a trigger on: only the
//! person's click on an agent's card does ([`super::approval`]).
//!
//! The reads and writes take a Gateway call as a function ([`list_with`]), so the workbench (its bots client) and the
//! desktop app's Settings (the window's account) share them.

use std::future::Future;

use chrono::{DateTime, Utc};
use nexus_client::bot_triggers::{self, BotTrigger, BotTriggerRequest, TriggerCatchUp, TriggerKind};
use nexus_cron::{Cron, Tz};
use serde::Serialize;
use serde_json::{Value, json};

use super::local_bots::new_thread;
use crate::NewThread;

/// The separator in a trigger's id as the schedule tools take it: `<bot id>/<trigger id>`. A schedule's own id has
/// none.
const SEPARATOR: char = '/';

/// A trigger's id for the schedule tools and Settings: `<bot id>/<trigger id>`.
pub fn reference(bot_id: &str, trigger_id: &str) -> String {
    format!("{bot_id}{SEPARATOR}{trigger_id}")
}

/// The bot and trigger an id names, when it names a trigger ([`reference`]).
pub fn parse_reference(id: &str) -> Option<(&str, &str)> {
    id.split_once(SEPARATOR)
        .filter(|(bot, trigger)| !bot.is_empty() && !trigger.is_empty() && !trigger.contains(SEPARATOR))
}

/// A cron line and the IANA time zone it runs in, as an agent or the editor gives them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CronAt {
    pub line: String,
    pub timezone: String,
}

impl CronAt {
    /// The line in the numeric form Gateway reads, and the zone by its canonical name; an error names what to fix.
    pub fn checked(&self) -> Result<CronAt, String> {
        let cron = Cron::parse(&self.line).map_err(|error| format!("cron: {}", error.line))?;
        let zone = nexus_cron::zone(&self.timezone).map_err(|error| format!("timezone: {error}"))?;
        Ok(CronAt {
            line: cron.line().to_string(),
            timezone: zone.name().to_string(),
        })
    }

    /// Its next `count` runs after `now`, in its own zone. Empty when the line or zone does not read.
    pub fn next_runs(&self, now: DateTime<Utc>, count: usize) -> Vec<DateTime<Tz>> {
        match (Cron::parse(&self.line), nexus_cron::zone(&self.timezone)) {
            (Ok(cron), Ok(zone)) => cron.next_runs_in(zone, now, count),
            _ => Vec::new(),
        }
    }
}

/// A personal bot that runs on its owner's computer (`runsOn: local`), as `GET /v1/bots` lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalBot {
    pub id: String,
    pub name: String,
    pub paused: bool,
    /// The bot as Gateway sent it: the agent, model and payment a run takes.
    pub raw: Value,
}

/// The local bots in `GET /v1/bots`' answer.
pub fn local_bots(answer: &Value) -> Vec<LocalBot> {
    answer["bots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|bot| bot["runsOn"] == "local" && bot["ownerKind"] != "company")
        .filter_map(|bot| {
            let id = bot["id"].as_str().filter(|id| !id.is_empty())?;
            Some(LocalBot {
                id: id.to_string(),
                name: bot["name"].as_str().unwrap_or_default().to_string(),
                paused: bot["paused"].as_bool().unwrap_or(false),
                raw: bot.clone(),
            })
        })
        .collect()
}

/// One local bot's trigger, whole.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalTrigger {
    /// [`reference`]: what the schedule tools and Settings name it by.
    pub id: String,
    pub bot_id: String,
    pub bot_name: String,
    /// The bot is paused: none of its triggers runs.
    pub bot_paused: bool,
    pub trigger_id: String,
    pub kind: TriggerKind,
    pub prompt: String,
    /// A `time` trigger's cron line and zone.
    pub cron: Option<CronAt>,
    /// A `time` trigger's interval, from an older bot.
    pub every_seconds: Option<u64>,
    pub enabled: bool,
    /// The project its runs start on (`filter.workbench.projectId`).
    pub project_id: Option<String>,
    /// The session whose agent added it (`filter.workbench.createdBy`); None: the person did.
    pub created_by: Option<String>,
    /// The Workbench schedule it moved from (`filter.workbench.scheduleId`).
    pub schedule_id: Option<String>,
    pub max_runs_per_day: Option<u32>,
    /// It runs a missed run once (`catchUp` other than `none`).
    pub catch_up: bool,
    /// The trigger as Gateway sent it, for a write that changes one field.
    #[serde(skip)]
    pub trigger: BotTrigger,
    #[serde(skip)]
    bot: Value,
}

impl LocalTrigger {
    /// "agent" or "person", as `list_schedules` says who added a schedule.
    pub fn added_by(&self) -> &'static str {
        if self.created_by.is_some() { "agent" } else { "person" }
    }

    /// The session a run of it starts, as the run would start it ([`new_thread`]); None when its bot or filter
    /// does not say.
    pub fn session(&self) -> Option<NewThread> {
        let claim = json!({
            "bot": self.bot,
            "trigger": { "filter": self.trigger.filter },
            "prompt": self.prompt,
        });
        new_thread(&claim, false).ok()
    }

    /// The write that turns it off, its other settings as they are.
    pub fn off_request(&self) -> BotTriggerRequest {
        let mut request = self.trigger.request();
        request.enabled = Some(false);
        request
    }

    /// The write that turns it on, its other settings as they are. Only the person's click on its card sends it.
    pub(crate) fn on_request(&self) -> BotTriggerRequest {
        let mut request = self.trigger.request();
        request.enabled = Some(true);
        request
    }
}

/// Bot `bot`'s triggers in `GET /v1/bots/{id}/triggers`' answer.
pub fn triggers_of(bot: &LocalBot, answer: &Value) -> Vec<LocalTrigger> {
    bot_triggers::read_triggers(answer)
        .into_iter()
        .map(|trigger| {
            let workbench = trigger
                .filter
                .as_ref()
                .map(|filter| filter["workbench"].clone())
                .unwrap_or(Value::Null);
            let text = |key: &str| {
                workbench[key]
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(str::to_string)
            };
            let schedule = trigger.schedule.as_ref();
            LocalTrigger {
                id: reference(&bot.id, &trigger.id),
                bot_id: bot.id.clone(),
                bot_name: bot.name.clone(),
                bot_paused: bot.paused,
                trigger_id: trigger.id.clone(),
                kind: trigger.kind,
                prompt: trigger.prompt.clone(),
                cron: schedule.and_then(|schedule| {
                    Some(CronAt {
                        line: schedule.cron.clone()?,
                        timezone: schedule.timezone.clone(),
                    })
                }),
                every_seconds: schedule.and_then(|schedule| schedule.every_seconds),
                enabled: trigger.enabled,
                project_id: text("projectId"),
                created_by: text("createdBy"),
                schedule_id: text("scheduleId"),
                max_runs_per_day: trigger.max_runs_per_day,
                catch_up: trigger.catch_up != Some(TriggerCatchUp::None),
                trigger,
                bot: bot.raw.clone(),
            }
        })
        .collect()
}

/// Every local bot's triggers, through `get` (a `GET` of a path). A Gateway without bots lists none; any other
/// failure is an error, so a trigger is never left out unseen.
pub async fn list_with<G, F>(get: G) -> Result<Vec<LocalTrigger>, String>
where
    G: Fn(String) -> F,
    F: Future<Output = nexus_client::Result<Value>>,
{
    let bots = match get(nexus_client::bots::BOTS.to_string()).await {
        Ok(answer) => local_bots(&answer),
        Err(error) if error.is_not_offered() => return Ok(Vec::new()),
        Err(error) => return Err(format!("Nexus could not read your local bots: {error}")),
    };
    let mut listed = Vec::new();
    for bot in &bots {
        let answer = get(bot_triggers::triggers(&bot.id))
            .await
            .map_err(|error| format!("Nexus could not read the triggers of “{}”: {error}", bot.name))?;
        listed.extend(triggers_of(bot, &answer));
    }
    Ok(listed)
}

/// Trigger `trigger_id` of local bot `bot_id`, read now through `get`.
pub async fn find_with<G, F>(get: G, bot_id: &str, trigger_id: &str) -> Result<LocalTrigger, String>
where
    G: Fn(String) -> F,
    F: Future<Output = nexus_client::Result<Value>>,
{
    let gone = || "That schedule no longer exists.".to_string();
    let bot = get(nexus_client::bots::one(bot_id))
        .await
        .map_err(|error| format!("Nexus could not read the bot: {error}"))?;
    let bot = local_bots(&json!({ "bots": [bot.get("bot").unwrap_or(&bot)] }))
        .pop()
        .ok_or_else(gone)?;
    let answer = get(bot_triggers::triggers(bot_id))
        .await
        .map_err(|error| format!("Nexus could not read the bot's triggers: {error}"))?;
    triggers_of(&bot, &answer)
        .into_iter()
        .find(|trigger| trigger.trigger_id == trigger_id)
        .ok_or_else(gone)
}

/// The bots client's `GET`, for [`list_with`] and [`find_with`].
pub fn client_get(
    gateway: &nexus_client::Client,
) -> impl Fn(String) -> futures::future::BoxFuture<'static, nexus_client::Result<Value>> + '_ {
    move |path| {
        let gateway = gateway.clone();
        Box::pin(async move { gateway.get(&path).await })
    }
}
