//! Why a local bot run's session failed, as one fixed line ([`super::local_bots`]). Gateway shows the line as the
//! run's outcome in the bot's chat. The line names a known cause and what the person does about it, and never repeats
//! the agent's own words: an error can carry paths, ids or a token.

use crate::event::WbEvent;

/// The agent's sign-in on this computer expired or is missing.
pub const SIGNED_OUT: &str = "The agent's sign-in on this computer has expired, so the run stopped. Sign the agent in \
     again in Nexus, then run the bot again.";
/// The agent's plan or the person's budget refused the call.
pub const AT_LIMIT: &str = "The agent reached a usage or spending limit, so the run stopped. Check the plan or budget \
     the bot pays with, then run it again.";
/// The model provider was overloaded or rate limited.
pub const BUSY: &str = "The model was overloaded or rate limited, so the run stopped. Run the bot again in a few \
     minutes.";
/// Any other error.
pub const FAILED: &str = "The agent's session ended with an error before the run finished. Open the run's session on \
     this computer to see why.";

/// What each cause's errors say, lower case, in the order they are tried.
const CAUSES: [(&str, &[&str]); 3] = [
    (
        SIGNED_OUT,
        &[
            "failed to authenticate",
            "authentication_error",
            "oauth token has expired",
            "oauth session",
            "invalid api key",
            "please run /login",
            "not logged in",
            "api error: 401",
        ],
    ),
    (
        AT_LIMIT,
        &[
            "billing_error",
            "api error: 402",
            "credit balance is too low",
            "usage limit",
            "spending limit",
        ],
    ),
    (
        BUSY,
        &["rate_limit_error", "api error: 429", "overloaded", "api error: 529"],
    ),
];

/// The line for a failed turn, from what its events said: the turn's error, an error event, and the agent's own text.
pub fn failure_line(events: &[WbEvent]) -> &'static str {
    let said: String = events
        .iter()
        .filter_map(|event| match event {
            WbEvent::TurnEnd { error, .. } => error.clone(),
            WbEvent::Error { text, detail } => Some(format!("{text} {}", detail.as_deref().unwrap_or_default())),
            WbEvent::Text { text, parent: None, .. } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    CAUSES
        .iter()
        .find(|(_, signs)| signs.iter().any(|sign| said.contains(sign)))
        .map_or(FAILED, |(line, _)| line)
}
