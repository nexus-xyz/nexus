use nexus_client::bot_sessions::{RunCard, read_card};
use serde_json::{Value, json};

use super::{QueueRow, queue_rows};

fn card(id: &str, message: Option<&str>, turn: Option<Value>) -> RunCard {
    read_card(&json!({
        "id": id, "botId": "bot_a", "status": "queued", "queuedAt": "2026-12-12T10:00:00Z", "message": message,
        "botSessionId": "bss_1", "sessions": [], "turn": turn
    }))
    .expect("a card")
}

fn mine(id: &str, text: &str) -> RunCard {
    card(id, Some(text), Some(json!({ "kind": "message", "state": "queued" })))
}

/// A waiting event of trigger `group` that carries `events` merged inputs.
fn event(id: &str, group: &str, source: &str, title: &str, events: usize) -> RunCard {
    let members: Vec<Value> = (0..events)
        .map(|n| json!({ "eventId": format!("ev_{id}_{n}"), "event": { "source": source, "title": title } }))
        .collect();
    let turn = json!({ "kind": "event", "state": "queued", "group": group, "members": members });
    card(id, None, Some(turn))
}

fn shown(rows: &[QueueRow]) -> Vec<String> {
    rows.iter()
        .map(|row| match row {
            QueueRow::Mine { card } => format!("mine {}", card.run.id),
            QueueRow::Event(event) => format!("{} {} ×{} {}", event.source, event.run, event.count, event.title),
        })
        .collect()
}

#[test]
fn the_persons_messages_wait_first_and_one_triggers_events_merge_into_one_row() {
    // Oldest first: a pull request, a schedule, the person's message, two more pull requests (one merged at lease).
    let queued = vec![
        event("brun_1", "trg_gh", "github", "#2241 opened", 1),
        event("brun_2", "trg_time", "time", "Check for new issues", 1),
        mine("brun_3", "Also tell me if anyone is already on it"),
        event("brun_4", "trg_gh", "github", "#2243 opened", 2),
    ];
    assert_eq!(
        shown(&queue_rows(&queued)),
        [
            "mine brun_3",
            "github brun_1 ×3 #2243 opened",
            "time brun_2 ×1 Check for new issues",
        ]
    );
}

#[test]
fn without_turns_the_queue_keeps_its_order_one_row_per_run() {
    let plain = |id: &str| card(id, None, None);
    let queued = vec![plain("brun_1"), card("brun_2", Some("Hi"), None), plain("brun_3")];
    assert_eq!(
        shown(&queue_rows(&queued)),
        ["mine brun_1", "mine brun_2", "mine brun_3"]
    );
}

#[test]
fn a_run_from_before_the_conversation_waits_first_as_gateway_drains_it_first() {
    // Oldest first: the person's message, then a run moved out of the conversation, then an event.
    let queued = vec![
        mine("brun_1", "What changed?"),
        card("brun_2", None, None),
        event("brun_3", "trg_time", "time", "Check", 1),
    ];
    assert_eq!(
        shown(&queue_rows(&queued)),
        ["mine brun_2", "mine brun_1", "time brun_3 ×1 Check"]
    );
}
