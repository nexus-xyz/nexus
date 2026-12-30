//! A cloud child's last turn, read from the events its machine sent Gateway
//! (`GET /v1/cloud/machines/{id}/history/{thread}/events`): the last turn end, and the agent's last text in that turn.

use serde_json::Value;

use crate::event::{TurnStatus, WbEvent};

/// How many of the latest events a read asks for.
pub(crate) const PAGE: usize = 200;

/// A cloud child's last finished turn.
#[derive(Debug, Clone, PartialEq)]
pub struct CloudTurn {
    /// The turn end's event number on the machine.
    pub seq: i64,
    pub status: TurnStatus,
    /// The agent's last text in that turn, else the turn's error. Empty when neither is in the page.
    pub text: String,
}

/// The seq of the last event in a page of history. None when history is off or empty.
pub fn last_seq(page: &Value) -> Option<i64> {
    if page.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let events = page.get("events").and_then(Value::as_array)?;
    events.iter().filter_map(|event| event.get("seq")?.as_i64()).max()
}

/// The last finished turn in a page of history. None when history is off, or no turn ended in the page.
pub fn last_turn(page: &Value) -> Option<CloudTurn> {
    if page.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let mut events: Vec<(i64, WbEvent)> = page
        .get("events")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|event| {
            let seq = event.get("seq").and_then(Value::as_i64)?;
            let body = event.get("body").and_then(Value::as_str)?;
            Some((seq, serde_json::from_str::<WbEvent>(body).ok()?))
        })
        .collect();
    events.sort_by_key(|(seq, _)| *seq);
    let end = events
        .iter()
        .rposition(|(_, event)| matches!(event, WbEvent::TurnEnd { .. }))?;
    let (seq, WbEvent::TurnEnd { status, error, .. }) = &events[end] else {
        return None;
    };
    let start = events[..end]
        .iter()
        .rposition(|(_, event)| matches!(event, WbEvent::TurnEnd { .. }))
        .map_or(0, |before| before + 1);
    let text = events[start..end]
        .iter()
        .rev()
        .find_map(|(_, event)| match event {
            WbEvent::Text { text, parent: None, .. } => Some(text.clone()),
            _ => None,
        })
        .or_else(|| error.clone())
        .unwrap_or_default();
    Some(CloudTurn {
        seq: *seq,
        status: *status,
        text,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn event(seq: i64, body: Value) -> Value {
        json!({"seq": seq, "at": seq, "body": body.to_string()})
    }

    #[test]
    fn reads_the_last_turn_and_its_last_top_level_text() {
        let page = json!({"enabled": true, "events": [
            event(1, json!({"kind": "user", "text": "Build it", "images": []})),
            event(2, json!({"kind": "turnStart", "turnId": "a"})),
            event(3, json!({"kind": "text", "id": "x", "text": "First answer", "parent": null})),
            event(4, json!({"kind": "turnEnd", "turnId": "a", "status": "completed", "costUsd": null, "durationMs": 1, "error": null})),
            event(5, json!({"kind": "turnStart", "turnId": "b"})),
            event(6, json!({"kind": "text", "id": "y", "text": "Done. Tests: 3 passed", "parent": null})),
            event(7, json!({"kind": "text", "id": "z", "text": "a sub-agent's words", "parent": "task"})),
            event(8, json!({"kind": "turnEnd", "turnId": "b", "status": "completed", "costUsd": null, "durationMs": 1, "error": null})),
            event(9, json!({"kind": "user", "text": "Next", "images": []})),
        ]});
        assert_eq!(
            last_turn(&page),
            Some(CloudTurn {
                seq: 8,
                status: TurnStatus::Completed,
                text: "Done. Tests: 3 passed".into()
            })
        );
    }

    #[test]
    fn a_failed_turn_with_no_text_says_its_error() {
        let page = json!({"events": [
            event(2, json!({"kind": "turnEnd", "turnId": "a", "status": "error", "costUsd": null, "durationMs": 1, "error": "No sign-in"})),
            event(1, json!({"kind": "turnStart", "turnId": "a"})),
        ]});
        let turn = last_turn(&page).expect("a turn");
        assert_eq!(
            (turn.seq, turn.status, turn.text.as_str()),
            (2, TurnStatus::Error, "No sign-in")
        );
    }

    #[test]
    fn no_turn_end_or_history_off_is_no_turn() {
        let running = json!({"events": [event(1, json!({"kind": "turnStart", "turnId": "a"}))]});
        assert_eq!(last_turn(&running), None);
        let off = json!({"enabled": false, "events": [
            event(1, json!({"kind": "turnEnd", "turnId": "a", "status": "completed", "costUsd": null, "durationMs": 1, "error": null})),
        ]});
        assert_eq!(last_turn(&off), None);
        assert_eq!(last_turn(&json!({"events": [{"seq": 1, "body": null}]})), None);
    }
}
