//! What a conversation's event rows say: the name of what woke the bot, the event's kind in words, and a fold's count.
//! Plain functions; the rows (`conv_rows.rs`) translate the English with `tr`.

use nexus_client::bot_conversation::LegacyReason;

use super::conv_blocks::Fold;

/// What woke the bot, named for a person: `time` is a schedule, `manual` is Run now.
pub fn source_name(source: &str) -> &'static str {
    match source {
        "time" => "Schedule",
        "github" => "GitHub",
        "slack" => "Slack",
        "linear" => "Linear",
        "webhook" => "Webhook",
        "bot" => "Another bot",
        "manual" => "Run now",
        "worker" => "A session it started",
        _ => "Event",
    }
}

/// An event's kind in words: `pull_request.opened` reads "Pull request opened".
pub fn kind_words(kind: &str) -> String {
    let words = kind.replace(['_', '.', '-'], " ");
    let mut chars = words.trim().chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A fold's title in English, with `{count}` for its number: a schedule's quiet turns are checks.
pub fn fold_title(fold: &Fold) -> &'static str {
    if fold.source == "time" {
        "{count} quiet checks"
    } else {
        "{count} quiet events"
    }
}

/// Why a conversation bot's run ran on its own session, in English for `tr`.
pub fn legacy_words(reason: LegacyReason) -> &'static str {
    match reason {
        LegacyReason::Image => "This ran on its own: the bot's conversation can't take images.",
        LegacyReason::StartFailed => "This ran on its own: the bot's conversation could not start.",
        LegacyReason::GenerationChurn => "This ran on its own: the bot's machine kept failing.",
        LegacyReason::Other => "This ran on its own, outside the bot's conversation.",
    }
}

/// `ms` (since 1970) as this computer's clock shows it: "15:50".
pub fn clock(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "conv_words_tests.rs"]
mod tests;
