//! Show Codex's own retry without exposing provider diagnostics or guessing a deadline.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::event::{NoticeKind, WbEvent};
use crate::provider_retry::Busy;

pub(super) fn notice(error: &Value) -> WbEvent {
    let details =
        [&error["message"], &error["additionalDetails"]].map(|v| v.as_str().unwrap_or_default().to_ascii_lowercase());
    let overloaded = Busy::of_codex(error.get("codexErrorInfo")) == Some(Busy::Overloaded)
        || details
            .iter()
            .any(|s| s.contains("overloaded") || s.contains("model is at capacity"));
    let delay_ms = details.iter().find_map(|s| delay(s));
    NoticeKind::CodexRetry { overloaded, delay_ms }.notice(if overloaded {
        "Model overloaded · Retrying"
    } else {
        "Codex retrying"
    })
}

fn delay(text: &str) -> Option<i64> {
    static WAIT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?x)\b(?:retry(?:ing)?|try\s+again)\s+(?:in|after)\s+
            (?:(\d{1,4})\s*m(?:in(?:ute)?s?)?\s*)?
            (?:(\d{1,5}(?:\.\d+)?)\s*(ms|s(?:ec(?:ond)?s?)?))?\b",
        )
        .unwrap()
    });
    let parts = WAIT.captures(text)?;
    let minutes = parts
        .get(1)
        .map_or(0, |m| m.as_str().parse::<i64>().unwrap_or_default());
    let unit = if parts.get(3).is_some_and(|m| m.as_str() == "ms") {
        1.
    } else {
        1000.
    };
    let rest = parts
        .get(2)
        .map_or(0., |m| m.as_str().parse::<f64>().unwrap_or_default());
    let ms = minutes * 60_000 + (rest * unit).ceil() as i64;
    (ms > 0).then_some(ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_explicit_waits_set_a_deadline() {
        assert_eq!(delay("retrying in 5m11s"), Some(311_000));
        assert_eq!(delay("please try again in 5 minutes 11 seconds."), Some(311_000));
        assert_eq!(delay("retry after 310.995s"), Some(310_995));
        assert_eq!(delay("retry in 250ms"), Some(250));
        assert_eq!(delay("retry in 0s"), None);
        assert_eq!(delay("503, retrying 1/5 after 12s of work"), None);
    }

    #[test]
    fn details_can_supply_the_delay_without_exposing_the_error() {
        assert_eq!(
            notice(&json!({"message":"Model is at capacity", "additionalDetails":"Retry in 12s"})),
            NoticeKind::CodexRetry {
                overloaded: true,
                delay_ms: Some(12_000)
            }
            .notice("Model overloaded · Retrying")
        );
        assert_eq!(
            notice(&json!({"message":"connection lost"})),
            NoticeKind::CodexRetry {
                overloaded: false,
                delay_ms: None
            }
            .notice("Codex retrying")
        );
    }
}
