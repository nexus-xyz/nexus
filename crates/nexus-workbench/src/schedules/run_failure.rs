//! Why a local bot run's session did not finish its turn, as one fixed line ([`super::local_bots`]). Gateway shows the
//! line as the run's outcome in the bot's chat. The line names a known cause and what the person does about it, and
//! never repeats the agent's own words: an error can carry paths, ids or a token.
//!
//! The cause comes from what the app recorded first: the turn's status, the plan's usage limit, and Nexus's own retries
//! of a passing provider fault ([`crate::provider_retry`]). Only a refused sign-in or key has no such record, so it is
//! read from the agent's error, in the exact forms the agents print.

use crate::event::{TurnStatus, WbEvent};
use crate::provider_retry;

/// The session was stopped before its turn finished: by the person, or as the app quit.
pub const STOPPED: &str = "The run's session was stopped before it finished.";
/// The agent's sign-in or API key was refused.
pub const SIGNED_OUT: &str = "The agent's sign-in or key was refused, so the run stopped. Check the agent's sign-in \
     in Nexus, then run the bot again.";
/// The plan or the account the bot pays with refused the call at its limit.
pub const AT_LIMIT: &str = "The agent reached a usage or spending limit, so the run stopped. Run the bot again once \
     the limit resets, or check what the bot pays with.";
/// The model's servers stayed busy through Nexus's retries.
pub const BUSY: &str = "The model's servers stayed busy after Nexus tried the turn again, so the run stopped. Run the \
     bot again later.";
/// Any other error.
pub const FAILED: &str = "The agent's session ended with an error before the run finished. Open the run's session on \
     this computer to see why.";

/// The exact error forms of a refused sign-in or key (Claude Code's `API Error: 401 …`, its `authentication_error`
/// body, its expired-session and sign-in prompts), lower case.
const SIGNED_OUT_SAYS: [&str; 6] = [
    "api error: 401",
    "authentication_error",
    "oauth token has expired",
    "oauth session expired",
    "please run /login",
    "invalid api key",
];

/// The exact error forms of a refused payment (`API Error: 402 …`, the `billing_error` body), lower case.
const AT_LIMIT_SAYS: [&str; 3] = ["api error: 402", "billing_error", "credit balance is too low"];

/// The line for a turn that ended without completing. `events` run up to its `TurnEnd`; `limited`: the session stopped
/// at its plan's usage limit (`ThreadSummary::limited`).
pub fn failure_line(events: &[WbEvent], limited: bool) -> &'static str {
    let (status, error) = match events.last() {
        Some(WbEvent::TurnEnd { status, error, .. }) => (*status, error.as_deref()),
        _ => (TurnStatus::Error, None),
    };
    if status == TurnStatus::Interrupted {
        return STOPPED;
    }
    if limited {
        return AT_LIMIT;
    }
    if error.is_some_and(provider_retry::gave_up) {
        return BUSY;
    }
    let said = errors(events, error).to_lowercase();
    if SIGNED_OUT_SAYS.iter().any(|sign| said.contains(sign)) {
        SIGNED_OUT
    } else if AT_LIMIT_SAYS.iter().any(|sign| said.contains(sign)) {
        AT_LIMIT
    } else {
        FAILED
    }
}

/// What the turn said about its failure: its error, its error events, and the agent's last message, where Claude Code
/// prints an API error. Earlier messages are the agent's work, not its failure.
fn errors(events: &[WbEvent], error: Option<&str>) -> String {
    let last = events.iter().rev().find_map(|event| match event {
        WbEvent::Text { text, parent: None, .. } if !text.trim().is_empty() => Some(text.clone()),
        _ => None,
    });
    let reported = events.iter().filter_map(|event| match event {
        WbEvent::Error { text, detail } => Some(format!("{text} {}", detail.as_deref().unwrap_or_default())),
        _ => None,
    });
    error
        .map(str::to_string)
        .into_iter()
        .chain(reported)
        .chain(last)
        .collect::<Vec<_>>()
        .join("\n")
}
