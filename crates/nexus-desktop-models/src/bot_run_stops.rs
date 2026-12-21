//! Why a bot run ended without starting, in words that History and the chat share. Gateway's card reason wins: a
//! machine Nexus's cloud account refused (`cloud_unavailable`), or a last attempt that did not start
//! (`start_failed`). Without one, the run itself tells the cases apart: a run that never left the queue waited too
//! long, and one that attempts took but never started used them up.

use nexus_client::bot_sessions::{RunCard, RunReasonCode};
use nexus_client::bots::BotRunStatus;

/// Why `card`'s run did not start: a title and the line under it. None for a run that started, or that ended for
/// another reason.
pub fn not_started(card: &RunCard) -> Option<(String, String)> {
    let run = &card.run;
    let tries = run.attempt.max(1);
    match card
        .reason
        .as_ref()
        .map(|reason| (reason.code, reason.error_code.as_deref()))
    {
        Some((RunReasonCode::CloudUnavailable, _)) => Some((
            "It couldn't start".into(),
            "Cloud machines aren't available right now.".into(),
        )),
        Some((RunReasonCode::StartFailed, code)) => {
            Some(("It did not start".into(), format!("{} {}", cause(code), tried(tries))))
        }
        _ if run.status != BotRunStatus::Expired || run.started_at.is_some() => None,
        // Gateway expires a run still queued after 6 hours, before any attempt took it.
        _ if run.attempt == 0 => Some(("It did not start".into(), "It waited more than 6 hours.".into())),
        // An attempt took it, and none of them started a session.
        _ => Some(("It did not start".into(), tried(tries))),
    }
}

/// What a start's error code means, and what to do about it. A limit names the limit, as Gateway's own answer does:
/// the provider did not fail. Only `cloud_provider_error` blames the provider. An unknown code blames no one.
fn cause(code: Option<&str>) -> &'static str {
    match code {
        Some("cloud_capacity") => "No cloud machine was free.",
        Some("cloud_busy") => "The cloud was busy starting machines.",
        Some("cloud_provider_error") => "The cloud provider failed.",
        // The organization's free plan runs one machine at a time, and another was running.
        Some("cloud_trial_limit") => {
            "On Free, your organization runs one cloud machine at a time, and another was running. Put it to sleep, \
             or see Billing to run more."
        }
        Some("cloud_trial_busy") => {
            "Free cloud machines were all in use. Try again in a few minutes, or see Billing to skip the wait."
        }
        Some("cloud_machine_limit") => "You have the most cloud machines you can keep. Delete one you no longer use.",
        Some("cloud_daily_starts") => {
            "The day's limit on cloud machine starts was reached. Starts open again at 00:00 UTC."
        }
        Some("session_failed") => "Its session failed before its turn.",
        Some("session_stopped") => "Its session stopped before its turn.",
        Some("session_not_ready") => "Its session did not reach its turn in time.",
        // Gateway saw no session when it checked: it cannot tell a start that never answered from a slow one.
        Some("session_not_created") => "No session was made for it in time.",
        _ => "Its cloud machine did not start.",
    }
}

fn tried(tries: u32) -> String {
    match tries {
        1 => "It tried once.".into(),
        n => format!("It tried {n} times."),
    }
}

#[cfg(test)]
#[path = "bot_run_stops_tests.rs"]
mod tests;
