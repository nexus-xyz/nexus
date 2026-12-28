//! Plays `fixtures/transcript/`: README.md in `fixtures/` describes a case.

use nexus_session_types::event::Decision;
use nexus_session_types::work_folds;
use nexus_view_models::steps::{Card, Entry, Fold, Part, Row, entries};
use nexus_view_models::tool_words::{answered, ask, ask_line, done, mcp_tool, now, target, verb};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Tools {
    tools: Vec<Tool>,
    answers: Vec<Answer>,
}

#[derive(Deserialize)]
struct Tool {
    name: String,
    tool: String,
    input: Option<Value>,
    expect: Value,
}

#[derive(Deserialize)]
struct Answer {
    tool: String,
    answer: Option<Decision>,
    #[serde(default)]
    moved: bool,
    expect: String,
}

fn tools() -> Tools {
    serde_json::from_str(include_str!("../fixtures/transcript/tools.json")).expect("a fixture file")
}

#[test]
fn a_tool_call_has_its_words() {
    let cases = tools().tools;
    assert!(!cases.is_empty());
    for case in cases {
        let tool = case.tool.as_str();
        let mut said = json!({
            "kind": format!("{:?}", work_folds::kind(tool)).to_lowercase(),
            "verb": verb(tool),
            "done": done(tool),
            "now": now(tool),
            "ask": ask(tool),
            "askLine": ask_line(tool),
        });
        if let Some(input) = &case.input {
            said["target"] = target(input).into();
        }
        if let Some(app) = mcp_tool(tool).and_then(|tool| tool.app_name()) {
            said["app"] = app.into();
        }
        assert_eq!(said, case.expect, "{}", case.name);
    }
}

#[test]
fn an_answered_request_says_its_answer() {
    let cases = tools().answers;
    assert!(!cases.is_empty());
    for case in cases {
        assert_eq!(answered(&case.tool, case.answer, case.moved), case.expect);
    }
}

#[derive(Deserialize)]
struct Steps {
    cases: Vec<Case>,
    thoughts: Vec<Thought>,
    earlier: Vec<Button>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    rows: Vec<Value>,
    expect: Value,
}

#[derive(Deserialize)]
struct Thought {
    ms: Option<u64>,
    expect: String,
}

#[derive(Deserialize)]
struct Button {
    steps: usize,
    expect: String,
}

fn steps() -> Steps {
    serde_json::from_str(include_str!("../fixtures/transcript/steps.json")).expect("a fixture file")
}

fn row(row: &Value) -> Row<'_> {
    let flag = |name: &str| row[name].as_bool().unwrap_or(false);
    match row.as_str() {
        Some("thought") => Row::Thought,
        Some("message") => Row::Message,
        Some("other") => Row::Other,
        tool => Row::Call {
            tool: tool.or(row["tool"].as_str()).expect("a row's tool"),
            failed: flag("failed"),
            marked: flag("marked"),
        },
    }
}

fn shown(entry: Entry) -> Value {
    let Card {
        rows,
        label,
        failed,
        parts,
        earlier,
    } = match entry {
        Entry::Row(row) => return row.into(),
        Entry::Card(card) => card,
    };
    let parts: Vec<Value> = parts
        .iter()
        .map(|part| match part {
            Part::Step(row) => (*row).into(),
            Part::Fold(fold @ Fold { rows, label, .. }) => {
                json!({ "fold": rows, "label": label, "facts": fold.facts() })
            }
        })
        .collect();
    let mut card = json!({ "card": rows, "label": label, "parts": parts });
    if failed > 0 {
        card["failed"] = failed.into();
    }
    if let Some(earlier) = earlier {
        card["earlier"] = json!({ "parts": earlier.parts, "steps": earlier.steps });
    }
    card
}

#[test]
fn steps_fold_into_cards() {
    let cases = steps().cases;
    assert!(!cases.is_empty());
    for case in cases {
        let rows: Vec<Row> = case.rows.iter().map(row).collect();
        let said: Vec<Value> = entries(&rows).into_iter().map(shown).collect();
        assert_eq!(Value::from(said), case.expect, "{}", case.name);
    }
}

#[test]
fn thoughts_and_the_button_have_their_words() {
    let Steps { thoughts, earlier, .. } = steps();
    assert!(!thoughts.is_empty() && !earlier.is_empty());
    for Thought { ms, expect } in thoughts {
        assert_eq!(work_folds::thinking_label(ms), expect);
    }
    for Button { steps, expect } in earlier {
        assert_eq!(work_folds::earlier_label(steps), expect);
    }
}
