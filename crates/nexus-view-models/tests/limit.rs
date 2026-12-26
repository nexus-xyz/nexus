//! Plays `fixtures/limit.json`: README.md in `fixtures/` describes a case.

use chrono::Utc;
use nexus_protocol::rows::SessionRow;
use nexus_session_types::limit_stop;
use nexus_view_models::limit::LimitBar;
use serde::Deserialize;
use serde_json::{Map, Value, json};

#[derive(Deserialize)]
struct File {
    now: i64,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    row: Map<String, Value>,
    expect: Value,
}

#[test]
fn a_usage_limit_says_what_happens_next() {
    let file: File = serde_json::from_str(include_str!("../fixtures/limit.json")).expect("a fixture file");
    assert!(!file.cases.is_empty());
    for case in file.cases {
        let mut row = json!({
            "id": "a", "kind": "code", "title": "Fix", "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
            "where": { "kind": "cloud" }, "org": null, "project": null, "agent": "claude", "model": null,
            "parent": null, "archived": false, "createdAt": "2026-12-01T00:00:00Z", "updatedAt": "2026-12-01T00:00:00Z",
        });
        row.as_object_mut().expect("an object").extend(case.row);
        let row: SessionRow = serde_json::from_value(row).expect("a session row");
        let shown = LimitBar::of(&row).map_or(Value::Null, |bar| {
            let button = bar
                .at_reset()
                .map(|one| json!({ "label": one.label(), "sends": one.sends() }));
            json!({ "text": limit_stop::text(bar.stop, file.now, &Utc), "atReset": button })
        });
        assert_eq!(shown, case.expect, "{}", case.name);
    }
}
