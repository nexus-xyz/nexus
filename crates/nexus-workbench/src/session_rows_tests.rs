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

fn ends(turn: &str, status: &str, error: Option<&str>) -> Value {
    json!({"kind": "turnEnd", "turnId": turn, "status": status, "costUsd": null, "durationMs": 1, "error": error})
}

/// Work after a failed turn, or its reason said already, leaves a later error to stand alone.
#[test]
fn only_the_error_that_says_why_a_turn_failed_carries_it() {
    let error = |text: &str| json!({"kind": "error", "text": text, "detail": null});
    let turns = |events: Vec<Value>| {
        let store = log(events);
        let whole: Vec<_> = read(&store, 0, PageSize::default())
            .into_iter()
            .map(|(_, turn, _)| turn)
            .collect();
        // The same on a page that starts right at the event.
        for (after, turn) in whole.iter().enumerate() {
            assert_eq!(
                read(&store, after as u64, PageSize::default())[0].1,
                *turn,
                "after {after}"
            );
        }
        whole.into_iter().map(|turn| turn.is_some()).collect::<Vec<_>>()
    };
    let notice = json!({"kind": "notice", "text": "A message was not read."});
    assert_eq!(
        turns(vec![ends("a", "error", None), notice, error("It stopped.")]),
        [true, false, true]
    );
    assert_eq!(
        turns(vec![ends("a", "error", Some("No credits.")), error(" No credits. ")]),
        [true, true]
    );
    let other = vec![
        ends("a", "error", Some("No credits.")),
        error("The disk is full."),
        error("No credits."),
    ];
    assert_eq!(turns(other), [true, false, false]);
    assert_eq!(
        turns(vec![ends("a", "error", None), text(1, "b"), error("It stopped.")]),
        [true, false, false]
    );
    assert_eq!(
        turns(vec![ends("a", "interrupted", None), error("It stopped.")]),
        [true, false]
    );
}

#[test]
fn the_last_turn_says_how_it_ended_and_one_reason() {
    let last = |events: Vec<Value>| {
        let store = log(events);
        let last = last_turn(&store.reader(), "t").expect("read");
        last.map(|last| (last.state.as_str().to_owned(), last.error))
    };
    let said = |state: &str, error: Option<&str>| Some((state.to_owned(), error.map(str::to_owned)));
    let error = |text: &str| json!({"kind": "error", "text": text, "detail": null});
    assert_eq!(last(vec![json!({"kind": "user", "text": "Go"})]), None);
    assert_eq!(
        last(vec![ends("a", "completed", None), error("Later.")]),
        said("done", None)
    );
    assert_eq!(
        last(vec![ends("a", "error", None), error("It stopped.")]),
        said("failed", Some("It stopped."))
    );
    let both = vec![ends("a", "error", Some("No credits.")), error("The disk is full.")];
    assert_eq!(last(both), said("failed", Some("No credits.")));
    assert_eq!(last(vec![ends("a", "error", None)]), said("failed", None));
    // Something cut the turn, and nothing says its end.
    let cut = json!({"kind": "turnStart", "turnId": "b"});
    assert_eq!(last(vec![ends("a", "completed", None), cut]), said("interrupted", None));
}

/// A row logged before notices said whom they are for says it all the same.
#[test]
fn an_old_notice_for_developers_says_so_on_the_wire() {
    let store = log([
        json!({"kind": "notice", "text": "Terminal bypass (own_shell): The agent has its own shell."}),
        json!({"kind": "notice", "text": "Mode: Ask first"}),
    ]);
    let whom = |(_, _, event): (u64, Option<String>, EventBody)| json!(event)["audience"].clone();
    let said: Vec<Value> = read(&store, 0, PageSize::default()).into_iter().map(whom).collect();
    assert_eq!(said, [json!("developer"), Value::Null]);
}

#[test]
fn a_row_says_what_it_is_a_fork_of_and_a_side_chat_is_no_fork() {
    let place = Place {
        kind: "local".into(),
        machine: None,
        name: None,
        online: None,
    };
    let fork_of = |source: Option<&str>, side_chat: bool| {
        let mut record = test_record("t", "gw|org");
        record.summary.source_thread_id = source.map(str::to_owned);
        record.summary.side_chat = side_chat;
        row(record, Around::default(), &place, &[]).fork_of
    };
    assert_eq!(fork_of(Some("a"), false).as_deref(), Some("a"));
    assert_eq!(fork_of(Some("a"), true), None);
    assert_eq!(fork_of(None, false), None);
}

/// Three turns, and what each holds.
fn three_turns() -> Store {
    let turn = |id: usize| {
        let turn = format!("tu_{id}");
        [
            json!({"kind": "user", "text": "Go"}),
            json!({"kind": "turnStart", "turnId": turn}),
            text(id, "x"),
            json!({"kind": "turnEnd", "turnId": turn, "status": "completed", "costUsd": null, "durationMs": 1,
                "error": null}),
        ]
    };
    log((1..4).flat_map(turn))
}

fn range(before: Option<u64>, turns: usize, events: usize) -> Range {
    Range {
        before: before.map(Seq),
        turns,
        events,
    }
}

/// Each event with its turn.
type Events = Vec<(u64, Option<String>)>;

/// The part's first event, whether it is cut, the turns before it, and its events.
fn part(store: &Store, range: Range, size: PageSize) -> (u64, bool, Option<u32>, Events) {
    let page = parts::read_part(&store.reader(), "t", &range, size, true).expect("a part");
    let part = page.part.expect("where it starts");
    let events = page.events.into_iter().map(|event| (event.seq.0, event.turn));
    (part.first.0, part.cut, part.turns_before, events.collect())
}

/// An app reads a session from its end, and then what comes before, until it has each event once.
#[test]
fn an_app_reads_a_session_back_from_its_end() {
    let store = three_turns();
    let size = PageSize::default();
    let turn = |id: &str| Some(id.to_owned());
    let (first, cut, before, events) = part(&store, range(None, 1, 500), size);
    assert_eq!((first, cut, before), (9, false, Some(2)));
    assert_eq!(
        events,
        [(9, None), (10, turn("tu_3")), (11, turn("tu_3")), (12, turn("tu_3"))]
    );
    let (first, cut, before, events) = part(&store, range(Some(9), 5, 500), size);
    assert_eq!((first, cut, before, events.len()), (1, false, Some(0), 8));
    assert_eq!(
        part(&store, range(Some(1), 5, 500), size),
        (1, false, Some(0), Vec::new())
    );
    let ahead = parts::read_part(&store.reader(), "t", &range(Some(14), 1, 500), size, false);
    assert_eq!(ahead.expect_err("the app has more"), PageError::Ahead(12));
}

/// A turn that is larger than a part comes in pieces. Each event still names its turn.
#[test]
fn a_large_turn_comes_in_pieces() {
    let store = three_turns();
    let size = PageSize::default();
    let turn = |id: &str| Some(id.to_owned());
    let (first, cut, before, events) = part(&store, range(None, 2, 2), size);
    assert_eq!(
        (first, cut, before),
        (11, true, Some(3)),
        "it holds the end of the third turn"
    );
    assert_eq!(events, [(11, turn("tu_3")), (12, turn("tu_3"))]);
    let (first, cut, before, events) = part(&store, range(Some(11), 2, 2), size);
    assert_eq!((first, cut, before), (9, false, Some(2)), "and this one its start");
    assert_eq!(events, [(9, None), (10, turn("tu_3"))]);
}
