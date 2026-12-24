use super::*;

const LARGE: usize = usize::MAX;

/// A session with one letter for each event: a message, the start of a turn, its end, or something else.
fn marks(events: &str) -> Vec<Mark> {
    let kind = |letter| match letter {
        'm' => Kind::Message,
        's' => Kind::TurnStart,
        'e' => Kind::TurnEnd,
        _ => Kind::Other,
    };
    let marks = events.chars().zip(1..).map(|(letter, seq)| Mark {
        seq,
        kind: kind(letter),
        bytes: 10,
    });
    let mut marks: Vec<Mark> = marks.collect();
    marks.reverse();
    marks
}

fn range(turns: usize, events: usize) -> Range {
    Range {
        before: None,
        turns,
        events,
    }
}

#[test]
fn a_part_starts_with_the_message_that_began_a_turn() {
    //       1234567890123456
    let log = "msxxemsxe.mmsxxe";
    let first = |turns| start(marks(log), &range(turns, 500), LARGE);
    assert_eq!(first(1), (11, false), "both messages began the last turn");
    assert_eq!(
        first(2),
        (6, false),
        "what comes after a turn's end belongs to that turn"
    );
    assert_eq!(first(3), (1, false));
    assert_eq!(first(9), (1, false), "the session has no more");
    assert_eq!(
        start(marks("xxmsxe"), &range(1, 500), LARGE),
        (1, false),
        "what comes before the first turn too"
    );
    assert_eq!(start(marks(""), &range(1, 500), LARGE), (1, false));
}

/// A person can write while a turn runs. That message is inside the turn.
#[test]
fn a_message_inside_a_turn_starts_no_part() {
    //                         12345678901
    assert_eq!(start(marks("msxemsxmxxx"), &range(1, 500), LARGE), (5, false));
    assert_eq!(
        start(marks("sxesxxmx"), &range(1, 500), LARGE),
        (4, false),
        "a turn with no message starts itself"
    );
}

#[test]
fn a_part_holds_whole_turns_or_a_piece_of_one() {
    //       12345678901234
    let log = "msxxxemsxxxxxe";
    assert_eq!(start(marks(log), &range(5, 10), LARGE), (7, false), "one turn fits");
    assert_eq!(start(marks(log), &range(5, 8), LARGE), (7, false), "just so");
    assert_eq!(start(marks(log), &range(5, 5), LARGE), (10, true), "a piece of a turn");
    assert_eq!(start(marks(log), &range(5, 500), 85), (7, false), "by its bytes");
    assert_eq!(start(marks(log), &range(5, 500), 35), (12, true));
    assert_eq!(
        start(marks(log), &range(5, 500), 1),
        (14, true),
        "one event always fits"
    );
}

/// Part after part, an app gets each event once, whatever the limits are.
#[test]
fn the_parts_of_a_session_hold_each_event_once() {
    let log = "xmsxxemsxe.mmsxxxxxxxxxxemsmxe";
    for turns in 1..4 {
        for events in 1..12 {
            let range = range(turns, events);
            let (mut end, mut seen) = (log.len(), 0);
            while end > 0 {
                let (first, _) = start(marks(&log[..end]).into_iter().take(events + 1), &range, LARGE);
                let first = usize::try_from(first).expect("a small number");
                assert!(
                    first >= 1 && first <= end && end + 1 - first <= events,
                    "{turns} {events} {first} {end}"
                );
                seen += end + 1 - first;
                end = first - 1;
            }
            assert_eq!(seen, log.len());
        }
    }
}

#[test]
fn a_call_says_which_part_it_asks_for() {
    let list = |args: serde_json::Value| Range::of_list(&serde_json::from_value(args).expect("arguments"));
    assert_eq!(list(serde_json::json!({"session": "a", "after": 3})), Ok(None));
    let part = list(serde_json::json!({"session": "a", "before": 9, "limit": 9000})).expect("a part");
    assert_eq!(
        part,
        Some(Range {
            before: Some(Seq(9)),
            turns: 10,
            events: 500
        })
    );
    assert_eq!(
        list(serde_json::json!({"session": "a", "last": 0})),
        Ok(Some(range(1, 500)))
    );
    let param = |args| list(args).expect_err("a refusal").param;
    assert_eq!(
        param(serde_json::json!({"session": "a", "after": 3, "before": 9})).as_deref(),
        Some("after")
    );
    assert_eq!(
        param(serde_json::json!({"session": "a", "countTurns": true})).as_deref(),
        Some("countTurns")
    );

    let watch = |args: serde_json::Value| Range::of_watch(&serde_json::from_value(args).expect("arguments"));
    assert_eq!(
        watch(serde_json::json!({"session": "a", "last": 3})),
        Some(range(3, 500))
    );
    assert_eq!(watch(serde_json::json!({"session": "a", "last": 3, "after": 4})), None);
    assert_eq!(watch(serde_json::json!({"session": "a"})), None);

    let before = |seq| Range {
        before: Some(Seq(seq)),
        ..range(1, 500)
    };
    assert_eq!(
        (range(1, 1).end(7), before(8).end(7), before(1).end(7), before(0).end(7)),
        (Some(7), Some(7), Some(0), Some(0))
    );
    assert_eq!(before(9).end(7), None, "the app has more than the server");
}
