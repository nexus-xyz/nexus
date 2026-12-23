use serde_json::json;

use super::*;
use core::prelude::v1::test;

#[test]
fn a_host_without_session_holds_offers_no_session_hold_and_follow_only_releases() {
    let old = known(&json!({ "hold": null, "answerWaitMinutes": 60 }));
    assert_eq!(old.session_holds, None);
    assert!(!offered(Choice::UntilArchived, Some(&old)));
    assert!(!offered(Choice::UntilArchived, None));
    assert!(offered(Choice::Hours(1), None));
    assert_eq!(changes(Choice::Follow, "t_1", Some(&old)), [json!({ "release": true })]);
    assert!(checked(Choice::Follow, "t_1", Some(&old)));
}

#[test]
fn a_session_hold_checks_its_row_and_follow_releases_it_first() {
    let new = known(&json!({
        "hold": null,
        "sessionHolds": [{ "session": "t_1", "until": "archived", "endsAt": 0 }],
        "settings": { "machineHoldMinutes": 480 }
    }));
    assert!(checked(Choice::UntilArchived, "t_1", Some(&new)));
    assert!(!checked(Choice::Follow, "t_1", Some(&new)));
    // Another session's hold leaves this one following the settings.
    assert!(checked(Choice::Follow, "t_2", Some(&new)));
    assert_eq!(hint(Choice::UntilArchived, Some(&new)).as_deref(), Some("at most 8 h"));
    assert_eq!(
        changes(Choice::Follow, "t_1", Some(&new)),
        [json!({ "session": "t_1", "release": true }), json!({ "release": true })]
    );
    assert_eq!(
        changes(Choice::UntilArchived, "t_1", Some(&new)),
        [json!({ "session": "t_1", "until": "archived" })]
    );
}

#[test]
fn a_timed_hold_of_the_persons_unchecks_follow() {
    let held = known(&json!({ "hold": { "until": 1, "by": "person" }, "sessionHolds": [] }));
    assert!(!checked(Choice::Follow, "t_1", Some(&held)));
    assert!(!checked(Choice::Hours(1), "t_1", Some(&held)));
    let agent = known(&json!({ "hold": { "until": 1, "by": "agent" }, "sessionHolds": [] }));
    assert!(checked(Choice::Follow, "t_1", Some(&agent)));
    assert_eq!(changes(Choice::Hours(4), "t_1", None), [json!({ "holdMinutes": 240 })]);
}
