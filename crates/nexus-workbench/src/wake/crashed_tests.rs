use serde_json::json;

use super::*;
use crate::StopReason;
use crate::event::Wake;
use crate::event::notice::{WakeupNotice, WakeupStep};
use crate::wake::TOOL;

const MINUTE: i64 = 60_000;

fn call(id: &str, input: serde_json::Value) -> WbEvent {
    WbEvent::Tool {
        id: id.into(),
        name: TOOL.into(),
        input,
        parent: None,
    }
}

fn set() -> WbEvent {
    call("toolu_1", json!({"delaySeconds": 600, "reason": "watching CI"}))
}

fn turn() -> WbEvent {
    WbEvent::TurnStart { turn_id: "turn".into() }
}

/// What the rows leave open: each event with the minute it was logged at.
fn open(events: Vec<(i64, WbEvent)>) -> Option<i64> {
    let rows: Vec<StoredEvent> = (1..)
        .zip(events)
        .map(|(seq, (minute, event))| StoredEvent {
            thread_id: "t".into(),
            seq,
            at: minute * MINUTE,
            event,
        })
        .collect();
    left_open(&rows, 0, Timing::default()).map(|due| due / MINUTE)
}

#[test]
fn a_wake_up_is_open_until_a_row_ends_it() {
    assert_eq!(open(vec![(0, turn())]), None);
    assert_eq!(open(vec![(0, turn()), (1, set())]), Some(11));
    assert_eq!(
        open(vec![(1, set()), (5, turn())]),
        Some(11),
        "an early turn is another one"
    );
    assert_eq!(open(vec![(1, set()), (11, turn())]), None, "that turn is the wake-up");
    let again = call("toolu_2", json!({"delaySeconds": 1200}));
    assert_eq!(open(vec![(1, set()), (2, again)]), Some(22), "the newer one counts");
    assert_eq!(
        open(vec![(1, set()), (2, call("toolu_2", json!({"stop": true})))]),
        None
    );
}

#[test]
fn a_wake_up_that_the_log_already_ended_or_keeps_is_not_open() {
    for lost in [
        Lost::Missed,
        Lost::Ended(None),
        Lost::MachineStop,
        Lost::Ended(Some(StopReason::Stop)),
        Lost::Late,
        Lost::Written,
        Lost::Dormant,
        Lost::Refused,
    ] {
        let line = WbEvent::notice(lost_notice(0, lost, |_| "14:32".into()));
        assert_eq!(open(vec![(1, set()), (2, line)]), None, "{lost:?}");
    }
    let kept = NoticeKind::Wakeup(WakeupNotice {
        session: "t".into(),
        call: "toolu_1".into(),
        wake: Wake {
            at: 11 * MINUTE,
            set_at: MINUTE,
            reason: String::new(),
        },
        step: WakeupStep::Waits,
    });
    assert_eq!(open(vec![(1, set()), (2, kept.notice("Nexus is updating."))]), None);
    assert_eq!(open(vec![(1, set()), (2, WbEvent::notice("Other words."))]), Some(11));
}

#[test]
fn a_forks_copied_wake_up_is_not_its_own() {
    let row = StoredEvent {
        thread_id: "fork".into(),
        seq: 1,
        at: 5 * MINUTE,
        event: set(),
    };
    let rows = [row];
    assert_eq!(left_open(&rows, 6 * MINUTE, Timing::default()), None);
    assert_eq!(left_open(&rows, 5 * MINUTE, Timing::default()), Some(15 * MINUTE));
}
