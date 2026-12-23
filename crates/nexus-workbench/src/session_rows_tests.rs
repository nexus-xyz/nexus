use serde_json::{Value, json};

use super::*;
use crate::store::{Store, test_record};

fn log(events: impl IntoIterator<Item = Value>) -> Store {
    let store = Store::in_memory().expect("store");
    store.insert_thread(&test_record("t", "s")).expect("session");
    for body in events {
        let event = serde_json::from_value(body).expect("a stored event");
        store.append("t", 1, &event).expect("append");
    }
    store
}

fn text(id: usize, text: &str) -> Value {
    json!({"kind": "text", "id": format!("m_{id}"), "text": text, "parent": null})
}

fn read(store: &Store, after: u64, size: PageSize) -> Vec<(u64, Option<String>, EventBody)> {
    let page = read_page(&store.reader(), "t", after, size).expect("a page");
    page.events
        .into_iter()
        .map(|event| (event.seq.0, event.turn, event.event))
        .collect()
}

/// An app that reads page after page gets each event once, with the turn it is in, wherever a page starts.
#[test]
fn an_event_names_its_turn_on_every_page() {
    let store = log([
        json!({"kind": "user", "text": "Go"}),
        json!({"kind": "turnStart", "turnId": "tu_1"}),
        text(1, "a"),
        text(2, "b"),
        json!({"kind": "turnEnd", "turnId": "tu_1", "status": "completed", "costUsd": null, "durationMs": 1,
            "error": null}),
        text(3, "c"),
    ]);
    let size = PageSize {
        events: 2,
        ..PageSize::default()
    };
    let mut seen = Vec::new();
    while let Some(last) = {
        let after = seen.last().map_or(0, |(seq, _)| *seq);
        let page = read(&store, after, size);
        seen.extend(page.iter().map(|(seq, turn, _)| (*seq, turn.clone())));
        page.last().map(|(seq, ..)| *seq)
    } {
        assert!(last <= 6);
    }
    let turn = Some("tu_1".to_owned());
    let turns = [None, turn.clone(), turn.clone(), turn.clone(), turn, None];
    assert_eq!(seen, (1..).zip(turns).collect::<Vec<_>>());
}

#[test]
fn a_page_ends_at_its_bytes_and_a_large_event_goes_alone() {
    let store = log([text(1, "a"), text(2, &"b".repeat(500)), text(3, "c"), text(4, "d")]);
    let size = PageSize {
        bytes: 200,
        event_bytes: 1_000,
        ..PageSize::default()
    };
    let seqs = |after| {
        read(&store, after, size)
            .iter()
            .map(|(seq, ..)| *seq)
            .collect::<Vec<_>>()
    };
    assert_eq!(seqs(0), [1]);
    assert_eq!(seqs(1), [2], "over the page's bytes, and still whole");
    assert_eq!(seqs(2), [3, 4]);

    let small = PageSize {
        event_bytes: 400,
        ..size
    };
    let page = read(&store, 1, small);
    let [(2, _, EventBody::Omitted { bytes, .. })] = page.as_slice() else {
        panic!("one event with its content left out: {page:?}");
    };
    assert!(*bytes > 500);
}

/// A row that changes between two pages moves no other row out of the next page.
#[test]
fn the_pages_of_a_list_hold_each_row_once() {
    let place = Place {
        kind: "local".into(),
        machine: None,
        name: None,
        online: None,
    };
    let rows = |times: [(&str, i64); 4]| {
        times
            .map(|(id, at)| {
                let mut record = test_record(id, "gw|org");
                record.summary.updated_at = at;
                (at, row(record, Around::default(), &place, &[]))
            })
            .to_vec()
    };
    let ids = |rows: &[SessionRow]| rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
    let (first, next) = page(rows([("a", 5), ("b", 9), ("c", 5), ("d", 1)]), None, Some(2)).expect("a page");
    assert_eq!(ids(&first), ["b", "a"]);
    let changed = rows([("a", 12), ("b", 9), ("c", 5), ("d", 1)]);
    let (second, last) = page(changed, next.as_deref(), Some(2)).expect("the next page");
    assert_eq!(ids(&second), ["c", "d"]);
    assert_eq!(last, None);
    assert!(page(rows([("a", 5), ("b", 9), ("c", 5), ("d", 1)]), Some("not-ours"), None).is_none());
}

/// A dev server alone leaves the session at rest. What the agent waits on does not, and a turn hides both.
#[test]
fn only_what_the_agent_waits_on_makes_a_row_wait() {
    let server = || RunningWork {
        listed: vec![event::BackgroundWork {
            kind: event::BackgroundKind::Shell,
            title: "npm run dev".into(),
            started_at: None,
            waits: false,
        }],
        total: 1,
        ..RunningWork::default()
    };
    let rests = background(false, server(), Vec::new()).expect("a server runs");
    assert_eq!((rests.waits, rests.waiting, rests.running), (false, 0, 1));
    let waits = background(false, server(), vec!["b".into()]).expect("it waits on a session");
    assert_eq!((waits.waits, waits.waiting, waits.running), (true, 1, 1));
    // The agent holds the session and does not say why.
    let holds = RunningWork {
        agent_holds: true,
        ..RunningWork::default()
    };
    let holds = background(false, holds, Vec::new()).expect("it waits");
    assert_eq!((holds.waits, holds.waiting), (true, 0));
    assert_eq!(background(true, server(), Vec::new()), None);
    assert_eq!(background(false, RunningWork::default(), Vec::new()), None);
}
