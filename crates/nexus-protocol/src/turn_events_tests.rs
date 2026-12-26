use serde_json::{Value, json};

use super::*;

fn event(body: Value) -> WbEvent {
    serde_json::from_value(body).expect("a stored event")
}

fn start(turn: &str) -> WbEvent {
    event(json!({"kind": "turnStart", "turnId": turn}))
}

fn end(turn: &str, status: &str) -> WbEvent {
    event(json!({"kind": "turnEnd", "turnId": turn, "status": status, "costUsd": 0.5, "durationMs": 1, "error": null}))
}

/// Turn `a`'s end by these marks, stored from event 2 on, one second apart.
fn end_of_a(marks: &[WbEvent]) -> Option<(TurnState, i64, i64, bool, Option<f64>)> {
    ended("a", (2..).zip(marks).map(|(seq, mark)| (seq, seq * 1_000, mark)))
        .map(|end| (end.state, end.seq, end.at, end.own, end.cost_usd))
}

#[test]
fn a_turn_ends_with_its_own_end_else_with_the_next_turn() {
    assert_eq!(end_of_a(&[]), None);
    for (status, state) in [
        ("completed", TurnState::Done),
        ("interrupted", TurnState::Interrupted),
        ("error", TurnState::Failed),
    ] {
        assert_eq!(
            end_of_a(&[end("a", status), start("b")]),
            Some((state, 2, 2_000, true, Some(0.5)))
        );
    }
    let cut = Some((TurnState::Interrupted, 2, 2_000, false, None));
    assert_eq!(
        end_of_a(&[start("b"), end("b", "completed")]),
        cut,
        "another turn's end"
    );
    assert_eq!(
        end_of_a(&[start("b"), end("a", "completed")]),
        Some((TurnState::Done, 3, 3_000, true, Some(0.5))),
        "its own end, late"
    );
}

#[test]
fn a_result_has_the_agents_own_last_text_and_every_calls_tokens() {
    let text =
        |text: &str, parent: Option<&str>| event(json!({"kind": "text", "id": "m", "text": text, "parent": parent}));
    let usage = |tokens: u64, parent: Option<&str>| {
        event(
            json!({"kind": "usage", "model": "m", "inputTokens": tokens, "outputTokens": 1, "cacheReadTokens": 2,
            "cacheWriteTokens": 3, "costUsd": 0.1, "parent": parent}),
        )
    };
    let said = [
        text("Looking.", None),
        usage(10, None),
        text("Done.", None),
        usage(20, Some("agent")),
        text("A sub-agent's words.", Some("agent")),
    ];
    let whole = result(&said, Some(0.5));
    assert_eq!(whole.text.as_deref(), Some("Done."));
    assert_eq!(whole.cost_usd, Some(0.5));
    let sum = Usage {
        input_tokens: 30,
        output_tokens: 2,
        cache_read_tokens: 4,
        cache_write_tokens: 6,
    };
    assert_eq!(whole.usage, Some(sum));
    assert_eq!(result(&[], None).usage, None, "the agent reported none");
}

#[test]
fn a_result_with_no_text_has_only_its_start() {
    let none = result(&[], None);
    assert_eq!(paged(none.clone(), 0, 3), Some(none.clone()));
    assert_eq!(paged(none, 1, 3), None);
}

#[test]
fn a_page_never_cuts_a_character_and_refuses_an_offset_that_does() {
    let page =
        |offset, units| text_page("ab😀cd😀", offset, units).map(|page| (page.text.clone(), page.length, page.next));
    assert_eq!(page(0, 3), Some(("ab".into(), 8, Some(2))));
    assert_eq!(page(2, 3), Some(("😀c".into(), 8, Some(5))));
    assert_eq!(page(5, 3), Some(("d😀".into(), 8, None)));
    assert_eq!(page(8, 3), Some((String::new(), 8, None)), "the end is a place too");
    assert_eq!(page(3, 3), None, "inside a character");
    assert_eq!(page(9, 3), None, "past the end");
    assert_eq!(
        page(2, 1),
        Some(("😀".into(), 8, Some(4))),
        "never an empty page before the end"
    );
    assert_eq!(
        text_page("", 0, 3).map(|page| (page.length, page.next)),
        Some((0, None))
    );
}
