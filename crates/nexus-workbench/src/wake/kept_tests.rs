use serde_json::json;

use super::*;

fn notice(session: &str, step: WakeupStep) -> WbEvent {
    NoticeKind::Wakeup(WakeupNotice {
        session: session.into(),
        call: "toolu_1".into(),
        wake: Wake {
            at: 1_000_000,
            set_at: 1,
            reason: "watching CI".into(),
        },
        step,
    })
    .notice("words")
}

fn rows(events: Vec<WbEvent>) -> Vec<StoredEvent> {
    let row = |(seq, event)| StoredEvent {
        thread_id: "t".into(),
        seq,
        at: seq,
        event,
    };
    (1..).zip(events).map(row).collect()
}

fn turn_start() -> WbEvent {
    WbEvent::TurnStart { turn_id: "turn".into() }
}

fn call(input: serde_json::Value) -> WbEvent {
    WbEvent::Tool {
        id: "toolu_2".into(),
        name: TOOL.into(),
        input,
        parent: None,
    }
}

/// The turn's own row takes the wake-up, so a crash or a second update after it starts nothing again, and one before
/// it loses nothing.
#[test]
fn a_kept_wake_up_waits_until_its_turn_starts_and_no_longer() {
    use WakeupStep::{Ended, Starts, Waits};
    let waits = |after: Vec<WbEvent>| {
        let events = [vec![turn_start(), notice("t", Waits)], after].concat();
        waiting("t", &rows(events)).map(|kept| kept.seq)
    };
    assert_eq!(waits(vec![]), Some(2));
    assert_eq!(waits(vec![notice("t", Starts)]), Some(2), "Nexus died before the turn");
    assert_eq!(waits(vec![notice("t", Starts), turn_start()]), None, "the turn started");
    assert_eq!(waits(vec![turn_start()]), Some(2), "another turn is not the wake-up");
    assert_eq!(waits(vec![notice("t", Ended)]), None);
    assert_eq!(
        waits(vec![call(json!({"delaySeconds": 60}))]),
        None,
        "a newer one counts"
    );
    assert_eq!(waits(vec![call(json!({"stop": true}))]), None);
    assert_eq!(
        waits(vec![notice("t", Waits)]),
        Some(3),
        "a second update writes it again"
    );
}

#[test]
fn a_forks_copy_of_the_row_is_not_the_forks_wake_up() {
    let copied = rows(vec![notice("source", WakeupStep::Waits)]);
    assert_eq!(waiting("fork", &copied), None);
}

/// Claude Code does not put its own text in the place of a marker that comes as a message.
#[test]
fn the_agent_gets_its_own_prompt_and_continue_with_the_reason_for_a_marker() {
    let asked = |text: &str| prompt(Some(&json!({ "prompt": text })), "watching CI");
    let fallback = format!("{CONTINUE}\n\nYou set a wake-up for now. Its reason: watching CI");
    assert_eq!(asked("/loop check CI"), "/loop check CI");
    assert_eq!(asked("<<autonomous-loop-dynamic>>"), fallback);
    assert_eq!(asked(" "), fallback);
    assert_eq!(prompt(None, "watching CI"), fallback);
    assert_eq!(prompt(None, ""), CONTINUE);
}
