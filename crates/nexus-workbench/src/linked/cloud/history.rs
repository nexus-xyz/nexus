//! A cloud session's history, read from the events its machine sent Gateway
//! (`GET /v1/cloud/machines/{id}/history/{thread}/events`): a cloud child's last turn (the last turn end, and the
//! agent's last text in that turn), and a mentioned session's last exchanges.

use serde_json::Value;

use crate::event::{StoredEvent, TurnStatus, WbEvent};
use crate::mentions;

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

/// The events of a page of history that this build reads, by their number on the machine, oldest first. None when
/// history is off.
fn events(page: &Value) -> Option<Vec<(i64, WbEvent)>> {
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
    Some(events)
}

/// A cloud session's last exchanges in a page of history ([`mentions::exchanges`]). None when history is off, or
/// when the page holds events but no prompt: the prompts are older than the page.
pub fn exchanges(page: &Value) -> Option<Vec<(String, Option<String>)>> {
    let events = events(page)?;
    let read = !events.is_empty();
    let stored: Vec<StoredEvent> = events
        .into_iter()
        .map(|(seq, event)| StoredEvent {
            thread_id: String::new(),
            seq,
            at: 0,
            event,
        })
        .collect();
    let said = mentions::exchanges(&stored);
    (!said.is_empty() || !read).then_some(said)
}

/// The last finished turn in a page of history. None when history is off, or no turn ended in the page.
pub fn last_turn(page: &Value) -> Option<CloudTurn> {
    let events = events(page)?;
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
    fn a_page_gives_its_exchanges_and_none_when_its_prompts_are_older_or_history_is_off() {
        let page = json!({"events": [
            event(3, json!({"kind": "text", "id": "y", "text": "Ported.", "parent": null})),
            event(1, json!({"kind": "user", "text": "Port it", "images": []})),
            event(4, json!({"kind": "user", "text": "Test it", "images": []})),
        ]});
        assert_eq!(
            exchanges(&page),
            Some(vec![
                ("Port it".to_string(), Some("Ported.".to_string())),
                ("Test it".to_string(), None)
            ])
        );
        assert_eq!(exchanges(&json!({"events": []})), Some(vec![]));
        let older = json!({"events": [event(9, json!({"kind": "text", "id": "y", "text": "Done", "parent": null}))]});
        assert_eq!(exchanges(&older), None);
        assert_eq!(exchanges(&json!({"enabled": false, "events": []})), None);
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
