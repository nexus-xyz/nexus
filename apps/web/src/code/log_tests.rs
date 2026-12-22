use serde_json::{Value, json};

use super::*;

fn events(events: &[Value]) -> Vec<StoredEvent> {
    events
        .iter()
        .enumerate()
        .map(|(ix, event)| {
            let stored = json!({"seq": ix + 1, "at": format!("2026-12-21T07:00:{ix:02}Z"), "event": event});
            serde_json::from_value(stored).expect("a stored event")
        })
        .collect()
}

#[test]
fn a_step_that_cannot_show_says_so_in_its_place() {
    let log = Log::read(&events(&[
        json!({"kind": "text", "id": "m_1", "text": "Before"}),
        json!({"kind": "omitted", "bytes": 2048, "reason": "It is too large to send."}),
        json!({"kind": "aKindFromLater", "x": 1}),
        json!({"kind": "text", "id": "m_2", "text": "After"}),
    ]));
    let lines: Vec<String> = log.lines().into_iter().map(|line| line.text.to_string()).collect();
    assert_eq!((lines.len(), lines[0].as_str()), (4, "Before"), "{lines:?}");
    assert!(lines[1].starts_with("Nexus left out this step"), "{lines:?}");
    assert!(lines[2].starts_with("This version of Nexus cannot show"), "{lines:?}");
    assert_eq!(log.starts, [1, 2, 3, 4]);
}

#[test]
fn the_turn_that_runs_begins_after_the_last_one_that_ended() {
    let mut log = vec![
        json!({"kind": "turnStart", "turnId": "tu_1"}),
        json!({"kind": "text", "id": "m_1", "text": "Done."}),
        json!({"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "durationMs": 10}),
    ];
    let ended = Log::read(&events(&log));
    assert_eq!(ended.after_last_turn(), ended.blocks.len());
    log.push(json!({"kind": "turnStart", "turnId": "tu_2"}));
    log.push(json!({"kind": "text", "id": "m_2", "text": "Again."}));
    let runs = Log::read(&events(&log));
    let first = &runs.blocks[runs.after_last_turn()];
    assert!(matches!(first, Block::Text(text) if text == "Again."), "{first:?}");
}
