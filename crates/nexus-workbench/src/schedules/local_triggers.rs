//! Local bots' triggers, as Settings › Schedules and the agents' schedule tools see them. A schedule that moved to a
//! local bot ([`super::to_bots`]), or an agent's cron schedule ([`super::agents`]), runs as a `time` trigger of a bot
//! that runs `local`. Its cron line keeps an explicit IANA time zone. The host that runs local bots reads lines and
//! zones ([`Crons`]) with `nexus-cron`, so this crate, which the CLI links, carries no time zone database.
//!
//! The person sees every such trigger, and can always turn one off or delete it: the list reads every local bot's
//! triggers, a bot whose read fails is listed with its error and the rest stay, and Turn off and Delete act on the
//! trigger itself, on Gateway. No call here turns a trigger on: only the person's click on an agent's card does
//! ([`super::approval`]).
//!
//! The reads take a Gateway `GET` as a function ([`list_with`]), so any caller with its own Gateway client can share
//! them. A write sends the trigger's own fields back as Gateway sent them
//! ([`LocalTrigger::write_body`]), so a value this client does not know is kept, not reset.

use std::future::Future;

use chrono::{DateTime, FixedOffset, Utc};
use nexus_client::bot_triggers::{self, BotTrigger, TriggerCatchUp, TriggerKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::local_bots::new_thread;
use crate::NewThread;

/// The separator in a trigger's id as the schedule tools take it: `<bot id>/<trigger id>`. A schedule's own id has
/// none.
const SEPARATOR: char = '/';

/// The fields a trigger write takes, as Gateway's contract names them (`PUT /v1/bots/{id}/triggers/{triggerId}`).
const WRITE_FIELDS: [&str; 11] = [
    "kind",
    "prompt",
    "schedule",
    "filter",
    "notify",
    "reportTo",
    "maxRunsPerDay",
    "overlap",
    "catchUp",
    "allowedSenders",
    "enabled",
];

/// A bot's fields that change while it runs, not by an edit: they stay out of its approved config ([`bot_hash`]).
const BOT_STATE: [&str; 9] = [
    "paused",
    "pausedReason",
    "pausedAt",
    "resumesAt",
    "skippedCount",
    "lastRunAt",
    "createdAt",
    "updatedAt",
    "nextRunAt",
];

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CronAt {
    pub line: String,
    pub timezone: String,
}

/// How a host reads cron lines in IANA zones: the one that runs local bots, with `nexus-cron` (`Host::crons`).
pub trait Crons: Send + Sync {
    /// The line in the numeric form Gateway reads, and the zone by its name; an error names what to fix.
    fn check(&self, cron: &CronAt) -> Result<CronAt, String>;
    /// Its next `count` runs after `after`, each once across daylight saving changes, on its zone's clock. Empty when
    /// the line or zone does not read.
    fn next_runs(&self, cron: &CronAt, after: DateTime<Utc>, count: usize) -> Vec<DateTime<FixedOffset>>;
}

/// A bot that runs on its owner's computer (`runsOn: local`), as `GET /v1/bots` lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalBot {
    pub id: String,
    pub name: String,
    pub paused: bool,
    /// The organization's bot: only its owners and admins change it.
    pub company: bool,
    /// The bot as Gateway sent it: the agent, model and payment a run takes.
    pub raw: Value,
}

/// The local bots in `GET /v1/bots`' answer: personal and the organization's.
pub fn local_bots(answer: &Value) -> Vec<LocalBot> {
    answer["bots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|bot| bot["runsOn"] == "local")
        .filter_map(local_bot)
        .collect()
}

fn local_bot(bot: &Value) -> Option<LocalBot> {
    let id = bot["id"].as_str().filter(|id| !id.is_empty())?;
    Some(LocalBot {
        id: id.to_string(),
        name: bot["name"].as_str().unwrap_or_default().to_string(),
        paused: bot["paused"].as_bool().unwrap_or(false),
        company: bot["ownerKind"] == "company",
        raw: bot.clone(),
    })
}

/// `value` with its object keys sorted, at every depth: the same content writes the same text.
fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            Value::Object(
                keys.into_iter()
                    .map(|key| (key.clone(), canonical(&map[key])))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

/// The bot's config as one digest: everything Gateway sent but its running state ([`BOT_STATE`]). A change to its
/// agent, model, payment, trust, grants, projects or anything else changes it.
pub fn bot_hash(bot: &Value) -> String {
    let mut config = bot.clone();
    if let Some(map) = config.as_object_mut() {
        for key in BOT_STATE {
            map.remove(key);
        }
    }
    let digest = Sha256::digest(canonical(&config).to_string().as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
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
    /// The organization's bot: only its owners and admins turn it off or delete it.
    pub company: bool,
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
    /// The session whose agent added it (`filter.workbench.createdBy`, or `adoptedFrom` once the person turned it on
    /// in its bot's page); None: the person did.
    pub created_by: Option<String>,
    /// The person turned an agent's trigger on in its bot's page: it is theirs now (`adoptedFrom`).
    pub adopted: bool,
    /// The Workbench schedule it moved from (`filter.workbench.scheduleId`).
    pub schedule_id: Option<String>,
    pub max_runs_per_day: Option<u32>,
    /// It runs a missed run once or more (`catchUp` other than `none`).
    pub catch_up: bool,
    /// The trigger as this client reads it.
    #[serde(skip)]
    pub trigger: BotTrigger,
    /// The trigger as Gateway sent it.
    #[serde(skip)]
    pub raw: Value,
    #[serde(skip)]
    bot: Value,
}

impl LocalTrigger {
    /// "agent" or "person", as `list_schedules` says who added a schedule.
    pub fn added_by(&self) -> &'static str {
        if self.created_by.is_some() { "agent" } else { "person" }
    }

    /// The session a run of it starts, as the run would start it ([`new_thread`]); None when its bot or filter
    /// does not say. An agent's trigger names its project in its filter, so no project link is read.
    pub fn session(&self) -> Option<NewThread> {
        let claim = json!({
            "bot": self.bot,
            "trigger": { "filter": self.trigger.filter },
            "prompt": self.prompt,
        });
        new_thread(&claim, false, &[]).ok()
    }

    /// What a due run does while the last one still works, as a Workbench schedule says it. When the trigger does not
    /// say, or says what this client does not know, the card says the loosest: runs can overlap.
    pub fn overlap(&self) -> super::Overlap {
        match self.trigger.overlap {
            Some(bot_triggers::TriggerOverlap::Skip) => super::Overlap::Skip,
            Some(bot_triggers::TriggerOverlap::QueueOne) => super::Overlap::Queue,
            _ => super::Overlap::Allow,
        }
    }

    /// The `PUT` body that saves it as Gateway sent it, switched `enabled`: every field a write takes, each value as
    /// sent, so one this client does not know (a newer `catchUp`, `overlap` or `notify`) is kept.
    pub fn write_body(&self, enabled: bool) -> Value {
        let mut body: Map<String, Value> = WRITE_FIELDS
            .iter()
            .filter_map(|key| {
                let value = self.raw.get(*key).filter(|value| !value.is_null())?;
                Some(((*key).to_string(), value.clone()))
            })
            .collect();
        body.insert("enabled".into(), json!(enabled));
        Value::Object(body)
    }

    /// What runs, as one text: every field a write takes but `enabled`, keys sorted. The person approves this.
    pub fn spec(&self) -> String {
        let mut body = self.write_body(false);
        if let Some(map) = body.as_object_mut() {
            map.remove("enabled");
        }
        canonical(&body).to_string()
    }

    /// Its bot's config digest ([`bot_hash`]).
    pub fn bot_config(&self) -> String {
        bot_hash(&self.bot)
    }
}

/// Bot `bot`'s triggers in `GET /v1/bots/{id}/triggers`' answer.
pub fn triggers_of(bot: &LocalBot, answer: &Value) -> Vec<LocalTrigger> {
    let raws: Vec<&Value> = answer["triggers"].as_array().into_iter().flatten().collect();
    bot_triggers::read_triggers(answer)
        .into_iter()
        .map(|trigger| {
            let raw = raws
                .iter()
                .find(|raw| raw["id"] == trigger.id.as_str())
                .map_or(Value::Null, |raw| (*raw).clone());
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
                company: bot.company,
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
                created_by: text("createdBy").or_else(|| text("adoptedFrom")),
                adopted: text("createdBy").is_none() && text("adoptedFrom").is_some(),
                schedule_id: text("scheduleId"),
                max_runs_per_day: trigger.max_runs_per_day,
                catch_up: trigger.catch_up != Some(TriggerCatchUp::None),
                trigger,
                raw,
                bot: bot.raw.clone(),
            }
        })
        .collect()
}

/// A local bot whose triggers did not read: it stays listed, with why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotFailure {
    pub bot_id: String,
    pub bot_name: String,
    pub company: bool,
    pub error: String,
}

/// Every local bot's triggers, and the bots whose triggers did not read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listed {
    pub triggers: Vec<LocalTrigger>,
    pub failed: Vec<BotFailure>,
}

/// Whether Gateway answered that the thing is not there: a 404 or 410.
fn gone(error: &nexus_client::Error) -> bool {
    matches!(error, nexus_client::Error::Core(core) if core.status == 404 || core.status == 410)
}

/// Every local bot's triggers, through `get` (a `GET` of a path). A Gateway without bots lists none, and a bot deleted
/// meanwhile (404) is left out. A bot whose triggers fail to read any other way is in `failed`: the others stay
/// listed. Err only when the bots themselves do not read.
pub async fn list_with<G, F>(get: G) -> Result<Listed, String>
where
    G: Fn(String) -> F,
    F: Future<Output = nexus_client::Result<Value>>,
{
    let bots = match get(nexus_client::bots::BOTS.to_string()).await {
        Ok(answer) => local_bots(&answer),
        Err(error) if error.is_not_offered() => return Ok(Listed::default()),
        Err(error) => return Err(format!("Nexus could not read your local bots: {error}")),
    };
    let mut listed = Listed::default();
    for bot in &bots {
        match get(bot_triggers::triggers(&bot.id)).await {
            Ok(answer) => listed.triggers.extend(triggers_of(bot, &answer)),
            Err(error) if gone(&error) => {}
            Err(error) => listed.failed.push(BotFailure {
                bot_id: bot.id.clone(),
                bot_name: bot.name.clone(),
                company: bot.company,
                error: format!("Nexus could not read its schedules: {error}"),
            }),
        }
    }
    Ok(listed)
}

/// What a trigger write's failure says: gone, refused for a bot the organization manages, or the error.
pub fn write_failure(error: &nexus_client::Error, company: bool) -> Option<String> {
    if gone(error) && !company {
        // Deleted meanwhile: it runs no more either.
        return None;
    }
    Some(
        if company && matches!(error, nexus_client::Error::Core(core) if matches!(core.status, 403 | 404)) {
            MANAGED.to_string()
        } else {
            error.to_string()
        },
    )
}

/// What a person who may not change an organization's bot reads.
pub const MANAGED: &str = "Managed by your organization. Ask an owner or admin of the organization to turn it off or \
                           delete it.";

/// Trigger `trigger_id` of local bot `bot_id`, read now through `get`. A bot or trigger that is not there (404)
/// says so.
pub async fn find_with<G, F>(get: G, bot_id: &str, trigger_id: &str) -> Result<LocalTrigger, String>
where
    G: Fn(String) -> F,
    F: Future<Output = nexus_client::Result<Value>>,
{
    let missing = || "That schedule no longer exists.".to_string();
    let read = |error: nexus_client::Error, what: &str| {
        if gone(&error) {
            missing()
        } else {
            format!("Nexus could not read the {what}: {error}")
        }
    };
    let bot = get(nexus_client::bots::one(bot_id))
        .await
        .map_err(|error| read(error, "bot"))?;
    let bot = local_bot(bot.get("bot").unwrap_or(&bot))
        .filter(|bot| bot.raw["runsOn"] == "local")
        .ok_or_else(missing)?;
    let answer = get(bot_triggers::triggers(bot_id))
        .await
        .map_err(|error| read(error, "bot's triggers"))?;
    triggers_of(&bot, &answer)
        .into_iter()
        .find(|trigger| trigger.trigger_id == trigger_id)
        .ok_or_else(missing)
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
