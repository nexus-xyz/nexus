use nexus_client::bot_sessions::{RunCard, read_card};
use serde_json::{Value, json};

use super::*;
use crate::bot_runs::woke_by;

fn card(id: &str, turn: Value, sessions: Value) -> RunCard {
    read_card(&json!({
        "id": id, "botId": "bot_a", "status": "done", "queuedAt": "2026-12-12T10:00:00Z",
        "sessions": sessions, "turn": turn
    }))
    .expect("a card")
}

fn end(id: &str, session: &str, origin: &str) -> RunCard {
    let turn = json!({ "kind": "worker_end", "generation": 1, "state": "done",
        "worker": { "sessionId": session, "originRun": origin, "title": "Check #2241" } });
    card(id, turn, json!([]))
}

#[test]
fn a_turns_workers_sit_under_it_and_take_their_title_when_their_end_is_on_the_page() {
    let event = json!({ "kind": "event", "generation": 1, "state": "done" });
    let started = card(
        "brun_1",
        event,
        json!([{ "id": "cs_run", "role": "run" }, { "id": "cs_a", "role": "worker" }, { "id": "cs_b", "role": "worker" }]),
    );
    let page = [end("brun_2", "cs_a", "brun_1"), started.clone()];
    let rows = worker_rows(&started, &page);
    let seen: Vec<(&str, &str, bool)> = rows
        .iter()
        .map(|row| (row.session.as_str(), row.label.as_str(), row.done))
        .collect();
    assert_eq!(seen, [("cs_a", "Check #2241", true), ("cs_b", "Worker 2", false)]);
    assert!(
        worker_rows(&page[0], &page).is_empty(),
        "its end is a row under the turn that started it"
    );
}

#[test]
fn an_end_whose_turn_is_on_another_page_keeps_its_worker_and_says_so() {
    let alone = end("brun_9", "cs_a", "brun_1");
    let rows = worker_rows(&alone, std::slice::from_ref(&alone));
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].session.as_str(), rows[0].done), ("cs_a", true));
    assert_eq!(woke_by(&alone, None).short, "A worker finished · Check #2241");
}

#[test]
fn an_end_whose_worker_its_starting_turn_does_not_list_keeps_its_row() {
    let event = json!({ "kind": "event", "generation": 1, "state": "done" });
    let started = card("brun_1", event, json!([{ "id": "cs_run", "role": "run" }]));
    let page = [end("brun_2", "cs_a", "brun_1"), started.clone()];
    assert!(worker_rows(&started, &page).is_empty());
    let rows = worker_rows(&page[0], &page);
    assert_eq!(
        rows.iter()
            .map(|row| (row.session.as_str(), row.done))
            .collect::<Vec<_>>(),
        [("cs_a", true)]
    );
}
