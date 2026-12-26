use serde_json::json;

use super::*;

#[test]
fn reads_sessions_and_skips_ones_without_an_id() {
    let named = json!({ "id": "s1", "title": "  Plan the launch " });
    let untitled = json!({ "id": "s2", "title": "" });
    assert_eq!(
        SessionSummary::from_json(&named),
        Some(SessionSummary {
            id: "s1".into(),
            title: "Plan the launch".into(),
            day: None,
            at_ms: None,
        })
    );
    assert_eq!(
        SessionSummary::from_json(&untitled).map(|s| s.title),
        Some("Untitled".into())
    );
    assert_eq!(SessionSummary::from_json(&json!({ "title": "x" })), None);
}

#[test]
fn reads_days_and_times() {
    assert_eq!(epoch_day("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(epoch_day("2000-03-01T12:00:00Z"), Some(11_017));
    assert_eq!(epoch_day("2026-11-05"), Some(20_762));
    assert_eq!(epoch_day("not a date"), None);
    assert_eq!(epoch_ms("1970-01-02T00:01:02Z"), Some(86_462_000));
}
