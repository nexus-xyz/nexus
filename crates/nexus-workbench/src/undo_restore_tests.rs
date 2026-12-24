use super::*;
use crate::event::TurnStatus;
use crate::{Rewind, conversation, reverted_spans};

fn log(events: Vec<WbEvent>) -> Vec<StoredEvent> {
    let stored = |(seq, event)| StoredEvent {
        thread_id: "t".into(),
        seq,
        at: seq,
        event,
    };
    (1..).zip(events).map(stored).collect()
}

fn ends(cursor: &str) -> WbEvent {
    WbEvent::TurnEnd {
        turn_id: cursor.into(),
        status: TurnStatus::Completed,
        cost_usd: None,
        duration_ms: 1,
        error: None,
        cursor: Some(cursor.into()),
    }
}

fn user() -> WbEvent {
    WbEvent::User {
        text: "next".into(),
        images: vec![],
        from: None,
        inbox_ids: vec![],
    }
}

fn restores(turn: i64) -> WbEvent {
    WbEvent::Revert {
        turn,
        files: 1,
        copy: Some(format!("copy-{turn}")),
    }
}

fn undoes(revert: i64) -> WbEvent {
    WbEvent::RevertUndone { revert, files: 1 }
}

#[test]
fn a_restore_that_was_taken_back_reverts_nothing() {
    let turns = || vec![ends("a"), ends("b"), ends("c"), restores(1)];
    let kept = |events: &[StoredEvent]| {
        let (kept, rewind) = conversation(events, crate::SessionAgent::Claude);
        (kept.into_iter().map(|(seq, _)| seq).collect::<Vec<_>>(), rewind)
    };
    let restored = log(turns());
    assert_eq!(kept(&restored), (vec![1], Some(Rewind::At("a".into()))));
    assert_eq!(reverted_spans(&restored), [(1, 4)]);
    let back = log([turns(), vec![undoes(4)]].concat());
    assert_eq!(kept(&back), (vec![1, 2, 3], None));
    assert_eq!(reverted_spans(&back), []);
    assert_eq!(crate::copied_until(&back, i64::MAX).len(), 3);
}

/// An edit of a message still asks for its exact point after a restore that came to nothing.
#[test]
fn an_earlier_rewind_is_still_asked_for() {
    let edit = || WbEvent::Rewind {
        before: 2,
        cursor: Some("a".into()),
    };
    let events = log(vec![ends("a"), ends("b"), edit(), restores(1)]);
    assert!(!rewind_required(&events));
    let events = log(vec![ends("a"), ends("b"), edit(), restores(1), undoes(4)]);
    assert!(rewind_required(&events));
}

#[test]
fn only_the_last_restore_can_be_taken_back_and_not_after_a_message() {
    let last = |events: Vec<WbEvent>| last_restore(&log(events)).map(|restore| restore.seq);
    assert_eq!(last(vec![ends("a")]), None);
    assert_eq!(last(vec![ends("a"), ends("b"), restores(1)]), Some(3));
    assert_eq!(last(vec![ends("a"), ends("b"), restores(1), user()]), None);
    let twice = || vec![ends("a"), ends("b"), ends("c"), restores(2), restores(1)];
    assert_eq!(last(twice()), Some(5));
    assert_eq!(offered(&log(twice())), Some(1));
    let without_copy = |files| WbEvent::Revert {
        turn: 1,
        files,
        copy: None,
    };
    assert_eq!(offered(&log(vec![ends("a"), ends("b"), without_copy(1)])), None);
    assert_eq!(offered(&log(vec![ends("a"), ends("b"), without_copy(0)])), Some(1));
    // One after the other, back to where it began.
    assert_eq!(last([twice(), vec![undoes(5)]].concat()), Some(4));
    assert_eq!(last([twice(), vec![undoes(5), undoes(4)]].concat()), None);
}

#[test]
fn a_restore_from_an_older_log_reads_and_writes_the_same() {
    let old = serde_json::json!({"kind": "revert", "turn": 1, "files": 2});
    let read: WbEvent = serde_json::from_value(old.clone()).expect("an older log");
    assert_eq!(serde_json::to_value(&read).ok(), Some(old));
}
