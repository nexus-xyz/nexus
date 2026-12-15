use std::collections::{HashMap, HashSet};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Serialize, Serializer};

use super::PlanLogin;
use crate::allowance::LOW_ALLOWANCE;
use crate::event::{SessionAgent, Via};
use crate::harness::harness;
use crate::linked::{self, SubsessionAgents};
use crate::plan_book::{LimitReading, LimitSource, LoginReading};
use crate::plans::{Limit, NoReading};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installation {
    Installed,
    NotInstalled,
}

pub type Inventory = HashMap<SessionAgent, Installation>;
pub type Stops = HashMap<PlanLogin, DateTime<Utc>>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UsageReport {
    #[serde(serialize_with = "time")]
    pub checked_at: DateTime<Utc>,
    pub agents: Vec<AgentUsage>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AgentUsage {
    #[serde(serialize_with = "agent_id")]
    pub agent: SessionAgent,
    pub account: String,
    pub plan: Option<&'static str>,
    pub active: bool,
    pub payer: Payer,
    pub subsessions: bool,
    #[serde(flatten)]
    pub status: Status,
    pub left_percent: Option<f64>,
    #[serde(serialize_with = "optional_time")]
    pub resets_at: Option<DateTime<Utc>>,
    pub limits: Vec<UsageLimit>,
    pub resets_available: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn agent_id<S: Serializer>(agent: &SessionAgent, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(agent.as_str())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Payer {
    Plan,
    Nexus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "status", content = "reason", rename_all = "snake_case")]
pub enum Status {
    Ok,
    Low,
    Exhausted,
    Unknown(Reason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    SignedOut,
    ApiKey,
    Unsupported,
    Failed,
    GoogleCloud,
    Unavailable,
    Expired,
    NoReader,
    NotInstalled,
    ModelUnmatched,
    NotRead,
}

impl From<NoReading> for Reason {
    fn from(reason: NoReading) -> Self {
        match reason {
            NoReading::SignedOut => Self::SignedOut,
            NoReading::ApiKey => Self::ApiKey,
            NoReading::Unsupported => Self::Unsupported,
            NoReading::Failed => Self::Failed,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UsageLimit {
    pub label: String,
    pub models: Vec<String>,
    pub used_percent: f64,
    pub left_percent: f64,
    #[serde(serialize_with = "optional_time")]
    pub resets_at: Option<DateTime<Utc>>,
    pub source: LimitSource,
    #[serde(serialize_with = "optional_time")]
    pub fetched_at: Option<DateTime<Utc>>,
    pub age_s: Option<i64>,
}

fn time<S: Serializer>(at: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&at.to_rfc3339_opts(SecondsFormat::AutoSi, true))
}

fn optional_time<S: Serializer>(at: &Option<DateTime<Utc>>, serializer: S) -> Result<S::Ok, S::Error> {
    match at {
        Some(at) => time(at, serializer),
        None => serializer.serialize_none(),
    }
}

/// The context for a report. Without inventory, a missing read does not tell whether an agent is installed.
pub struct ReportOptions<'a> {
    pub agent: Option<SessionAgent>,
    pub model: Option<&'a str>,
    pub via: Option<Via>,
    pub subsessions: SubsessionAgents,
    pub inventory: Option<&'a Inventory>,
    pub stops: &'a Stops,
}

/// Report the known logins and explain missing reads for agents without a login in the last host result.
pub fn report(readings: &[LoginReading<'_>], now: DateTime<Utc>, options: ReportOptions<'_>) -> UsageReport {
    let mut agents = Vec::new();
    let mut seen = HashSet::new();
    for reading in readings {
        let plan = reading.plan;
        if options.agent.is_none_or(|agent| agent == plan.agent) {
            seen.insert(plan.agent);
            agents.push(entry(plan.agent, Some(reading), now, &options));
        }
    }
    let candidates = match options.agent {
        Some(agent) => vec![agent],
        None => SessionAgent::ALL.to_vec(),
    };
    for agent in candidates {
        if !seen.contains(&agent) {
            agents.push(entry(agent, None, now, &options));
        }
    }
    UsageReport {
        checked_at: now,
        agents,
    }
}

fn entry(
    agent: SessionAgent,
    reading: Option<&LoginReading<'_>>,
    now: DateTime<Utc>,
    options: &ReportOptions<'_>,
) -> AgentUsage {
    let plan = reading.map(|reading| reading.plan);
    let account = plan.and_then(|plan| plan.account.clone());
    let raw_limits = reading.map(|reading| reading.limits.as_slice()).unwrap_or_default();
    let google_cloud = plan.is_some_and(|plan| plan.google_cloud);
    let unavailable = plan.is_some_and(|plan| plan.unavailable);
    let payer = if options.via == Some(Via::Nexus)
        && crate::allowance::source(agent, linked::child_via(agent, Via::Nexus), None)
            == Some(crate::allowance::Source::Nexus)
    {
        Payer::Nexus
    } else {
        Payer::Plan
    };
    let unmatched = agent == SessionAgent::Antigravity
        && options.model.is_some_and(|model| {
            raw_limits.iter().any(|read| !read.limit.models.is_empty())
                && !raw_limits.iter().any(|read| names_model(read.limit, model))
        });
    let limits: Vec<_> = raw_limits
        .iter()
        .filter(|read| !unmatched && applies(agent, read.limit, options.model))
        .filter_map(|read| usage_limit(read, now))
        .collect();
    let limiting = limits
        .iter()
        .filter(|limit| limit.resets_at.is_none_or(|at| at > now))
        .min_by(|a, b| a.left_percent.total_cmp(&b.left_percent));
    let stop = options
        .stops
        .get(&(agent, account.clone()))
        .copied()
        .filter(|at| *at > now);
    let missing = || {
        if google_cloud {
            Reason::GoogleCloud
        } else if let Some(reason) = plan.and_then(|plan| plan.no_reading) {
            reason.into()
        } else if unmatched {
            Reason::ModelUnmatched
        } else if !limits.is_empty() {
            Reason::Expired
        } else if unavailable && raw_limits.is_empty() {
            Reason::Unavailable
        } else if !harness(agent).reads_plan_usage() {
            Reason::NoReader
        } else if options.inventory.and_then(|inventory| inventory.get(&agent)) == Some(&Installation::NotInstalled) {
            Reason::NotInstalled
        } else {
            Reason::NotRead
        }
    };
    let (status, left_percent, resets_at) = match (payer, stop, limiting) {
        (Payer::Nexus, _, _) => (Status::Ok, None, None),
        (Payer::Plan, Some(at), _) => (Status::Exhausted, Some(0.0), Some(at)),
        (Payer::Plan, None, Some(limit)) => {
            let left = limit.left_percent;
            let status = if left == 0.0 {
                Status::Exhausted
            } else if left <= LOW_ALLOWANCE as f64 {
                Status::Low
            } else {
                Status::Ok
            };
            (status, Some(left), limit.resets_at)
        }
        (Payer::Plan, None, None) => (Status::Unknown(missing()), None, None),
    };
    let note = if payer == Payer::Nexus {
        Some("This subsession runs through Nexus and does not use the plan's quota.".into())
    } else if unmatched {
        let mut groups: Vec<_> = raw_limits
            .iter()
            .filter(|read| !read.limit.models.is_empty())
            .filter_map(|read| public_label(&read.limit.label))
            .collect();
        groups.sort_unstable();
        groups.dedup();
        Some(if groups.is_empty() {
            "No quota group matches the requested model.".into()
        } else {
            format!(
                "No quota group matches the requested model. Quota groups: {}.",
                groups.join(", ")
            )
        })
    } else if unavailable && !limits.is_empty() {
        Some("Claude did not report current limits. These are the last known readings.".into())
    } else if reading.is_some_and(|reading| reading.cached) {
        Some("This reading came from a cache.".into())
    } else {
        None
    };
    AgentUsage {
        agent,
        account: account.unwrap_or_else(|| "own".into()),
        plan: plan.and_then(public_tier),
        active: reading.is_some_and(|reading| reading.active),
        payer,
        subsessions: options.subsessions.allows(agent),
        status,
        left_percent,
        resets_at,
        limits,
        resets_available: plan
            .and_then(|plan| plan.resets.as_ref())
            .map(|resets| resets.available),
        note,
    }
}

fn public_tier(plan: &crate::plans::PlanUsage) -> Option<&'static str> {
    let raw = plan.plan.as_deref();
    if plan.google_cloud {
        Some("Google Cloud")
    } else if plan.agent == SessionAgent::Antigravity && raw == Some("Google AI") {
        Some("Google AI")
    } else {
        raw.and_then(|raw| crate::plan_tier::tier(plan.agent, raw))
    }
}

fn names_model(limit: &Limit, model: &str) -> bool {
    nexus_client::local_agents::names_model(&limit.models, model)
}

fn applies(agent: SessionAgent, limit: &Limit, model: Option<&str>) -> bool {
    if !limit.models.is_empty() {
        return model.map_or(agent != SessionAgent::Claude, |model| {
            names_model(limit, model)
                || (agent == SessionAgent::Claude && names_model(limit, &crate::cycle::model_label(model)))
        });
    }
    if agent == SessionAgent::Claude
        && let Some(scope) = limit.label.strip_prefix("Weekly · ")
    {
        return model
            .filter(|model| !nexus_client::agents::is_auto_name(Some(model)))
            .is_some_and(|model| {
                nexus_client::local_agents::names_model(&[scope.to_owned()], &crate::cycle::model_label(model))
            });
    }
    true
}

fn usage_limit(read: &LimitReading<'_>, now: DateTime<Utc>) -> Option<UsageLimit> {
    let limit = read.limit;
    if !limit.used_percent.is_finite() {
        return None;
    }
    let used = limit.used_percent.clamp(0.0, 100.0);
    Some(UsageLimit {
        label: public_label(&limit.label).unwrap_or("Limit").into(),
        models: limit
            .models
            .iter()
            .filter_map(|model| public_label(model).map(str::to_owned))
            .collect(),
        used_percent: used,
        left_percent: 100.0 - used,
        resets_at: limit.resets_at.and_then(DateTime::from_timestamp_millis),
        source: read.source,
        fetched_at: read.at,
        age_s: read.at.map(|at| (now - at).num_seconds().max(0)),
    })
}

/// Model and window names may contain spaces and punctuation. Exclude paths, addresses and control characters.
fn public_label(label: &str) -> Option<&str> {
    (!label.is_empty() && label.len() <= 100 && label.chars().all(|c| c.is_alphanumeric() || " .·_-()+".contains(c)))
        .then_some(label)
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
