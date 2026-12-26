//! Why a local bot run's session did not finish its turn, as one fixed line ([`super::local_bots`]). Gateway shows the
//! line as the run's outcome in the bot's chat. The line names a known cause and what the person does about it, and
//! never repeats the agent's own words: an error can carry paths, ids or a token.
//!
//! The cause comes from what the app recorded first: the turn's status, the plan's usage limit, and Nexus's own retries
//! of a passing provider fault ([`crate::provider_retry`]). A refused sign-in or key, and a limit the app has not
//! recorded, have no such record, so they are read from the agent's error, in the exact forms the agents print.

use crate::event::{LimitStop, TurnStatus, WbEvent};
use crate::provider_retry;

/// The session was stopped before its turn finished: by the person, or as the app quit.
pub const STOPPED: &str = "The run's session was stopped before it finished.";
/// The agent's sign-in or API key was refused.
pub const SIGNED_OUT: &str = "The agent's sign-in or key was refused, so the run stopped. Check the agent's sign-in \
     in Nexus, then run the bot again.";
/// The plan or the account the bot pays with refused the call at its limit.
pub const AT_LIMIT: &str = "The agent reached a usage or spending limit, so the run stopped. Run the bot again once \
     the limit resets, or check what the bot pays with.";
/// The plan refused the call at its limit, and the session continues by itself at the reset ("Continue at reset").
pub const AT_LIMIT_LATER: &str = "The plan's usage limit stopped the run. Its session continues by itself when the \
     limit resets, but that work is not posted here: run the bot again to post a result.";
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

/// The exact error forms of a plan's usage limit (Claude Code's result at a 429), lower case.
const PLAN_LIMIT_SAYS: [&str; 2] = ["claude ai usage limit reached", "you've hit your limit"];

/// The exact error forms of a refused payment (`API Error: 402 …`, the `billing_error` body), lower case.
const PAYMENT_SAYS: [&str; 3] = ["api error: 402", "billing_error", "credit balance is too low"];

/// How an agent's message starts when the message is its API error, not its work, lower case.
const ERROR_MESSAGE_STARTS: [&str; 2] = ["api error:", "failed to authenticate"];

/// Whether a turn's error is the plan refusing it at its usage limit, in Claude Code's words.
pub fn plan_refused(error: &str) -> bool {
    let error = error.to_lowercase();
    PLAN_LIMIT_SAYS.iter().any(|sign| error.contains(sign))
}

/// The line for a turn that ended without completing. `events` run up to its `TurnEnd`; `limited`: the stop the app
/// recorded when the plan's usage limit stopped the session (`ThreadSummary::limited`).
pub fn failure_line(events: &[WbEvent], limited: Option<LimitStop>) -> &'static str {
    let (status, error) = match events.last() {
        Some(WbEvent::TurnEnd { status, error, .. }) => (*status, error.as_deref()),
        _ => (TurnStatus::Error, None),
    };
    if status == TurnStatus::Interrupted {
        return STOPPED;
    }
    match limited {
        Some(LimitStop { scheduled: true, .. }) => return AT_LIMIT_LATER,
        Some(_) => return AT_LIMIT,
        None => {}
    }
    if error.is_some_and(provider_retry::gave_up) {
        return BUSY;
    }
    let said = errors(events, error);
    let says = |signs: &[&str]| signs.iter().any(|sign| said.contains(sign));
    if says(&SIGNED_OUT_SAYS) {
        SIGNED_OUT
    } else if says(&PLAN_LIMIT_SAYS) || says(&PAYMENT_SAYS) {
        AT_LIMIT
    } else {
        FAILED
    }
}

/// What the turn said about its failure, lower case: its error, its error events, and the agent's last message when
/// that message is an API error, as Claude Code prints one. The agent's other words are its work, not its failure.
fn errors(events: &[WbEvent], error: Option<&str>) -> String {
    let last = events
        .iter()
        .rev()
        .find_map(|event| match event {
            WbEvent::Text { text, parent: None, .. } if !text.trim().is_empty() => Some(text.trim().to_lowercase()),
            _ => None,
        })
        .filter(|last| {
            let starts = ERROR_MESSAGE_STARTS
                .iter()
                .chain(&SIGNED_OUT_SAYS)
                .chain(&PLAN_LIMIT_SAYS);
            starts.chain(&PAYMENT_SAYS).any(|start| last.starts_with(start))
        });
    let reported = events.iter().filter_map(|event| match event {
        WbEvent::Error { text, detail, .. } => Some(format!("{text} {}", detail.as_deref().unwrap_or_default())),
        _ => None,
    });
    error
        .map(str::to_string)
        .into_iter()
        .chain(reported)
        .chain(last)
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase()
}
