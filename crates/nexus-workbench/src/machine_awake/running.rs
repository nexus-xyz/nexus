//! What keeps a cloud machine awake now, item by item, as its heartbeat reports it to Gateway (`running`) and
//! `host_keep_awake` shows it to the person (`holds`). Each item says whether it counts, and why not when it does not:
//!
//! - **off**: the person's setting for its kind is off ([`super::Keeps`]).
//! - **limit**: it ran past a limit. A question waited longer than the answer wait. A command or background task held
//!   the machine longer than [`super::CloudSettings::task_hold`]: it keeps running, but stops holding the machine. Or
//!   the machine was held longer than [`super::CloudSettings::machine_hold`] with no word from the person
//!   ([`limit_machine`]).
//!
//! A running turn always counts. With no settings from Gateway every item counts, as before the settings.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{CloudSettings, HeldBy, Hold, Keeps};
use crate::lease::{Claim, Lease, Work};

/// The most characters of a label.
pub const MAX_LABEL_CHARS: usize = 200;
/// The most items a heartbeat reports.
pub const MAX_REPORTED: usize = 50;

/// A kind of work, as the heartbeat names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// An agent's turn, the machine's setup or a scheduled run due soon. It always counts.
    Turn,
    /// A question that waits for the person's answer: it counts for the answer wait.
    Question,
    Command,
    Preview,
    Browser,
    Mcp,
    Subagent,
    AgentRequest,
    SessionHold,
}

/// Why an item does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    Off,
    Limit,
}

/// One item that holds the machine, or would hold it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub kind: Kind,
    /// What it is, for the person: `pnpm e2e`, `npm run dev on port 5173`.
    pub label: String,
    pub counted: bool,
    /// Why it does not count. None when it counts.
    pub why: Option<Why>,
    /// When it began, epoch ms. None when nobody saw it start.
    pub since: Option<i64>,
    /// Its session's id. Empty for work no session owns.
    pub session: String,
    /// A turn of its own session at any stage ([`Work::is_turn`]): the session's status shows it too.
    #[serde(skip)]
    pub turn: bool,
}

impl Running {
    fn drop_for(&mut self, why: Why) {
        self.counted = false;
        self.why = Some(why);
    }
}

/// The kind of a claim; None for a hold that is not reported item by item (the person's own timed hold, which the
/// heartbeat reports as `heldUntil`).
fn kind(claim: &Claim, hold: Option<&Hold>) -> Option<Kind> {
    Some(match claim.work {
        Work::Turn | Work::Starting | Work::Setup | Work::Schedule => Kind::Turn,
        Work::Approval => Kind::Question,
        Work::Command | Work::Watch | Work::Shell => Kind::Command,
        Work::Linked | Work::Subagent | Work::Wakeup => Kind::Subagent,
        Work::Browser => Kind::Browser,
        Work::Mcp => Kind::Mcp,
        Work::Preview => Kind::Preview,
        Work::SessionHold => Kind::SessionHold,
        Work::KeepAwake => match hold {
            Some(hold) if hold.by == HeldBy::Agent => Kind::AgentRequest,
            _ => return None,
        },
        // Only an update waits for it.
        Work::Review | Work::Install => return None,
    })
}

/// Whether the person's settings let `kind` hold the machine.
fn switched_on(kind: Kind, keeps: &Keeps) -> bool {
    match kind {
        Kind::Turn | Kind::Question | Kind::SessionHold => true,
        Kind::Command => keeps.commands,
        Kind::Preview => keeps.previews,
        Kind::Browser => keeps.browser,
        Kind::Mcp => keeps.mcp,
        Kind::Subagent => keeps.subagents,
        Kind::AgentRequest => keeps.agent_requests,
    }
}

/// Whether `claim` is a command or background task past the task limit at `now`.
fn past_task_limit(claim: &Claim, settings: &CloudSettings, now: i64) -> bool {
    let task = matches!(
        claim.work,
        Work::Command | Work::Watch | Work::Shell | Work::Subagent | Work::Mcp
    );
    let limit = i64::try_from(settings.task_hold().as_millis()).unwrap_or(i64::MAX);
    task && claim.since.is_some_and(|since| now.saturating_sub(since) >= limit)
}

/// The label of `claim`, with `title` giving a session's title by its id.
fn label(claim: &Claim, title: &dyn Fn(&str) -> String) -> String {
    let session = (!claim.thread.is_empty())
        .then(|| title(&claim.thread))
        .filter(|title| !title.trim().is_empty());
    let own = claim.title.trim();
    let text = match claim.work {
        _ if !own.is_empty() => own.to_string(),
        Work::Turn | Work::Starting | Work::Linked => session.unwrap_or_else(|| "an agent's turn".into()),
        Work::Approval => match session {
            Some(session) => format!("{session}: waiting for your answer"),
            None => "a question waiting for your answer".into(),
        },
        Work::Setup => "the machine's setup".into(),
        Work::Schedule => "a scheduled run due soon".into(),
        Work::Command => "a command".into(),
        Work::Watch => "a watched command".into(),
        Work::Review => "a command waiting for your answer".into(),
        Work::Shell => "a command in your terminal".into(),
        Work::Subagent => "a sub-agent".into(),
        Work::Wakeup => "a wake-up".into(),
        Work::KeepAwake => "an agent's request to stay awake".into(),
        Work::Browser => "a browser tab".into(),
        Work::Mcp => "an MCP tool call".into(),
        Work::Preview => "a previewed server".into(),
        Work::SessionHold => match session {
            Some(session) => format!("{session}: kept awake until you archive it"),
            None => "a session kept awake until you archive it".into(),
        },
        Work::Install => "an agent's install".into(),
    };
    text.chars().take(MAX_LABEL_CHARS).collect()
}

/// Every item of `lease`, judged by `settings` (None: an older Gateway, so everything counts) with the machine's
/// `hold`. The machine limit is left to [`limit_machine`]: it depends on the heartbeat's clock. `title` gives a
/// session's title by its id. A claim past its own end is left out, but a question past the answer wait is reported.
pub fn running(
    lease: &Lease,
    hold: Option<&Hold>,
    settings: Option<&CloudSettings>,
    title: &dyn Fn(&str) -> String,
) -> Vec<Running> {
    let now = lease.now();
    let keeps = settings.map(|settings| settings.keeps).unwrap_or_default();
    // A watched command's own claim holds already: its watch adds nothing.
    let commands: HashSet<&str> = lease
        .claims()
        .iter()
        .filter(|claim| claim.work == Work::Command)
        .map(|claim| claim.thread.as_str())
        .collect();
    let mut items = Vec::new();
    for claim in lease.claims() {
        if claim.work == Work::Watch && commands.contains(claim.thread.as_str()) {
            continue;
        }
        // Under the person's settings, a server left running holds the machine only while someone previews it: its
        // preview is its item. With an older Gateway it holds as a command, as before.
        if claim.serves && settings.is_some() {
            continue;
        }
        let Some(kind) = kind(claim, hold) else {
            continue;
        };
        let why = if !claim.live(now) {
            match kind {
                Kind::Question => Some(Why::Limit),
                _ => continue,
            }
        } else if !switched_on(kind, &keeps) {
            Some(Why::Off)
        } else if settings.is_some_and(|settings| past_task_limit(claim, settings, now)) {
            Some(Why::Limit)
        } else {
            None
        };
        items.push(Running {
            kind,
            label: label(claim, title),
            counted: why.is_none(),
            why,
            since: claim.since,
            session: claim.thread.clone(),
            turn: claim.work.is_turn(),
        });
    }
    items
}

/// The machine was held past the machine limit with no word from the person: nothing but a running turn holds it
/// now. Each other item that counted is dropped for the limit.
pub fn limit_machine(items: &mut [Running]) {
    for item in items.iter_mut().filter(|item| item.counted && item.kind != Kind::Turn) {
        item.drop_for(Why::Limit);
    }
}

/// Whether the machine is held past the machine limit at `now`: held without a break since `held_since`, with the
/// person's last word at `interacted_at`. Never without Gateway's settings.
pub fn past_machine_limit(
    settings: Option<&CloudSettings>,
    held_since: Option<i64>,
    interacted_at: Option<i64>,
    now: i64,
) -> bool {
    let (Some(settings), Some(held_since)) = (settings, held_since) else {
        return false;
    };
    let from = held_since.max(interacted_at.unwrap_or(i64::MIN));
    let limit = i64::try_from(settings.machine_hold().as_millis()).unwrap_or(i64::MAX);
    now.saturating_sub(from) >= limit
}

/// One item as the heartbeat sends it (`running`). Gateway refuses the whole heartbeat for one bad item, so it is
/// always valid: a contract kind, a label of at most [`MAX_LABEL_CHARS`] characters, and `why` only when it does not
/// count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reported {
    pub kind: Kind,
    pub label: String,
    pub counted: bool,
    pub why: Option<Why>,
}

/// The items a heartbeat reports, at most [`MAX_REPORTED`]: turns and questions first, then those that count, each
/// group newest first. The oldest go when there are more. An item nobody saw start counts as new.
pub fn reported(items: &[Running]) -> Vec<Reported> {
    let rank = |item: &Running| match item.kind {
        Kind::Turn | Kind::Question => 0,
        _ if item.counted => 1,
        _ => 2,
    };
    let mut ranked: Vec<&Running> = items.iter().collect();
    ranked.sort_by_key(|item| (rank(item), std::cmp::Reverse(item.since.unwrap_or(i64::MAX))));
    ranked
        .into_iter()
        .take(MAX_REPORTED)
        .map(|item| Reported {
            kind: item.kind,
            label: item.label.chars().take(MAX_LABEL_CHARS).collect(),
            counted: item.counted,
            why: if item.counted { None } else { item.why },
        })
        .collect()
}

#[cfg(test)]
#[path = "running_tests.rs"]
mod tests;
