use core::prelude::v1::test;

use nexus_workbench::schedules::local_triggers::{LocalBot, triggers_of};
use serde_json::json;

use super::*;

fn trigger(enabled: bool, created_by: Option<&str>) -> LocalTrigger {
    of_bot(enabled, created_by, false)
}

fn of_bot(enabled: bool, created_by: Option<&str>, company: bool) -> LocalTrigger {
    let bot = LocalBot {
        id: "bot_1".into(),
        name: "Morning triage".into(),
        paused: false,
        company,
        raw: json!({ "id": "bot_1", "agent": "claude-code", "runsOn": "local" }),
    };
    let mut workbench = json!({ "projectId": "p_1" });
    if let Some(session) = created_by {
        workbench["createdBy"] = json!(session);
    }
    let answer = json!({ "triggers": [{
        "id": "trg_1", "kind": "time", "prompt": "Triage",
        "schedule": { "cron": "0 9 * * 1-5", "timezone": "America/New_York" },
        "filter": { "workbench": workbench }, "enabled": enabled,
    }]});
    triggers_of(&bot, &answer).pop().expect("a trigger")
}

fn now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-12-15T10:42:00Z")
        .expect("a time")
        .with_timezone(&Utc)
}

#[test]
fn a_row_says_the_line_its_zone_and_who_added_it() {
    assert_eq!(
        detail(&trigger(true, None)),
        "Weekdays at 09:00 · 0 9 * * 1-5 · America/New_York · On · Added by you"
    );
    assert_eq!(
        detail(&trigger(false, Some("t_lead"))),
        "Weekdays at 09:00 · 0 9 * * 1-5 · America/New_York · Off · waiting for you · Added by an agent"
    );
    assert_eq!(
        detail(&of_bot(true, None, true)),
        "Weekdays at 09:00 · 0 9 * * 1-5 · America/New_York · On · Managed by your organization"
    );
}

#[test]
fn a_row_lists_three_runs_in_its_zone_and_on_this_computer() {
    assert_eq!(
        runs(&trigger(true, None), now(), "Europe/Lisbon"),
        [
            "Next: Today 09:00 · Wed, Dec 16, 09:00 · Thu, Dec 17, 09:00",
            "Here (Europe/Lisbon): Today 14:00 · Wed, Dec 16, 14:00 · Thu, Dec 17, 14:00",
        ]
    );
    assert_eq!(
        runs(&trigger(false, None), now(), "America/New_York"),
        ["Would run · Next: Today 09:00 · Wed, Dec 16, 09:00 · Thu, Dec 17, 09:00"]
    );
}

/// The person can always stop a trigger: Delete always, Turn off while it is on. Nothing here turns one on.
#[test]
fn a_trigger_can_always_be_turned_off_and_deleted() {
    assert_eq!(
        controls(&trigger(true, None), true),
        [Control::TurnOff, Control::Delete, Control::OpenBot]
    );
    assert_eq!(controls(&trigger(false, Some("t_lead")), false), [Control::Delete]);
}
