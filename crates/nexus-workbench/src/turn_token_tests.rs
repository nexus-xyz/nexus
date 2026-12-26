use std::collections::HashSet;

use serde_json::{Value, json};

use super::matching_call;
use crate::event::{StoredEvent, WbEvent};

fn rows(events: Vec<WbEvent>) -> Vec<StoredEvent> {
    events
        .into_iter()
        .enumerate()
        .map(|(n, event)| StoredEvent {
            thread_id: "t".into(),
            seq: n as i64 + 1,
            at: 0,
            event,
        })
        .collect()
}

fn start(turn: &str) -> WbEvent {
    WbEvent::TurnStart { turn_id: turn.into() }
}

fn tool(id: &str, name: &str, input: Value, parent: Option<&str>) -> WbEvent {
    WbEvent::Tool {
        id: id.into(),
        name: name.into(),
        input,
        parent: parent.map(String::from),
    }
}

fn result(id: &str) -> WbEvent {
    WbEvent::ToolResult {
        id: id.into(),
        output: String::new(),
        images: vec![],
        is_error: false,
        truncated: false,
        parent: None,
    }
}

const SAVE: &str = "mcp__nexus_app__bot_memory_save";

fn find(events: &[StoredEvent], args: Value) -> Option<String> {
    matching_call(events, "turn-2", SAVE, &args, &HashSet::new())
}

/// The agent's own call of this turn, with the same tool and arguments, open: it is the one.
#[test]
fn an_open_call_of_this_turn_with_the_same_arguments_matches() {
    let events = rows(vec![
        start("turn-1"),
        tool("a", SAVE, json!({"note": 1}), None),
        start("turn-2"),
        tool("b", SAVE, json!({"note": 2}), None),
    ]);
    assert_eq!(find(&events, json!({"note": 2})), Some("b".into()));
    assert_eq!(
        find(&events, json!({"note": 1})),
        None,
        "turn-1's call is not this turn's"
    );
    assert_eq!(find(&events, json!({"note": 3})), None, "other arguments");
    assert_eq!(
        matching_call(
            &events,
            "turn-2",
            "mcp__nexus_app__bot_memory_delete",
            &json!({"note": 2}),
            &HashSet::new()
        ),
        None,
        "another tool"
    );
}

/// A call with its result already, or one that used the token, lends nothing more.
#[test]
fn an_ended_or_already_lent_call_does_not_match() {
    let events = rows(vec![start("turn-2"), tool("b", SAVE, json!({}), None), result("b")]);
    assert_eq!(find(&events, json!({})), None);
    let events = rows(vec![start("turn-2"), tool("b", SAVE, json!({}), None)]);
    let lent = HashSet::from(["b".to_string()]);
    assert_eq!(matching_call(&events, "turn-2", SAVE, &json!({}), &lent), None);
}

/// A sub-agent's call matches when its Agent call is this turn's; one whose Agent call came in an earlier turn (a
/// background sub-agent) does not.
#[test]
fn a_sub_agents_call_matches_only_when_its_root_is_this_turns() {
    let events = rows(vec![
        start("turn-1"),
        tool("agent-1", "Agent", json!({"background": true}), None),
        start("turn-2"),
        tool("late", SAVE, json!({"from": "background"}), Some("agent-1")),
        tool("agent-2", "Agent", json!({}), None),
        tool("own", SAVE, json!({"from": "turn"}), Some("agent-2")),
    ]);
    assert_eq!(find(&events, json!({"from": "background"})), None);
    assert_eq!(find(&events, json!({"from": "turn"})), Some("own".into()));
}

/// Codex names an MCP call from its item's server and tool, which may be spelt otherwise than Claude Code's.
#[test]
fn a_codex_spelling_of_the_server_matches() {
    let events = rows(vec![
        start("turn-2"),
        tool("c", "mcp__nexus-app__bot_memory_save", Value::Null, None),
    ]);
    assert_eq!(find(&events, json!({})), Some("c".into()));
}
