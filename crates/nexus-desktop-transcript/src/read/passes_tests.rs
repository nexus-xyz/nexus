//! The passes over a session's blocks once they are read: where the model switched, and the pages its links name.

use serde_json::json;

use super::*;

fn message(seq: i64) -> Block {
    Block::User {
        seq,
        at: 0,
        text: "hi".into(),
        from: None,
        rewound: false,
        images: 0,
        image_data: Vec::new(),
    }
}

fn turn_on(seq: i64, model: Option<&str>) -> Block {
    Block::Turn {
        seq,
        at: 0,
        status: TurnStatus::Completed,
        duration_ms: 0,
        cost_usd: None,
        tokens: 0,
        model: model.map(str::to_string),
        agent: None,
        reverted: false,
    }
}

#[test]
fn a_turn_on_another_model_opens_with_a_switch_notice() {
    let blocks = vec![
        message(1),
        Block::Text("a".into()),
        turn_on(2, Some("claude-sonnet-5-5")),
        message(3),
        Block::Text("b".into()),
        turn_on(4, Some("claude-opus-5-5")),
    ];
    let (blocks, starts) = mark_model_switches(blocks, vec![1, 1, 2, 3, 3, 4]);
    assert_eq!(blocks[4], Block::Notice("Switched to Opus 5.5".into()));
    assert_eq!(starts, vec![1, 1, 2, 3, 3, 3, 4]);
    assert_eq!(
        blocks.iter().filter(|block| matches!(block, Block::Notice(_))).count(),
        1
    );
}

#[test]
fn the_same_model_the_first_turn_and_a_running_turn_mark_nothing() {
    let blocks = vec![
        message(1),
        turn_on(2, Some("claude-opus-5-5")),
        message(3),
        turn_on(4, Some("claude-opus-5-5-20261101")),
        message(5),
        turn_on(6, None),
        message(7),
        Block::Text("still writing".into()),
    ];
    let (marked, _) = mark_model_switches(blocks.clone(), (1..=8).collect());
    assert_eq!(marked, blocks);
}

#[test]
fn page_cards_keep_their_agent_path_and_event_positions() {
    let text = || Block::Text("[Draft](https://gw.example.com/app/acme/pages/pag_1)".into());
    let nested = || in_agent(&["agent".into()], text());
    let (blocks, starts) = place_pages(vec![nested(), nested(), text()], vec![1, 2, 3]);
    assert_eq!(starts, vec![1, 1, 2, 3, 3]);
    assert!(
        matches!(&blocks[1], Block::Inside {path, block} if path == &["agent"] && matches!(block.as_ref(), Block::Page { page_id, .. } if page_id == "pag_1"))
    );
    assert!(matches!(&blocks[4], Block::Page { page_id, .. } if page_id == "pag_1"));
}

#[test]
fn tool_calls_read_as_one_line() {
    assert_eq!(summarize(&json!({ "command": "cargo test\n--all" })), "cargo test");
    assert_eq!(summarize(&json!({ "file_path": "src/main.rs" })), "src/main.rs");
    assert_eq!(summarize(&json!({})), "");
}

#[test]
fn a_later_approval_updates_only_its_tool_row() {
    let shell = |id: &str, command: &str| WbEvent::Tool {
        id: id.into(),
        name: "Bash".into(),
        input: json!({ "command": command }),
        parent: None,
    };
    for (command, later_input) in [
        (
            "just",
            json!({
                "command": "just",
                "currentReport": 2,
                "reportedInputs": [
                    { "command": "make" },
                    { "command": "just", "args": ["check"] }
                ]
            }),
        ),
        // The later report can also replace the earlier one by retaining its command and adding details.
        ("make", json!({ "command": "make", "args": ["check"] })),
    ] {
        let approval = WbEvent::Approval {
            request_id: "request".into(),
            tool_use_id: Some("build".into()),
            tool: "Bash".into(),
            input: later_input.clone(),
            description: None,
            suggestions: Vec::new(),
            parent: None,
            feature: None,
        };
        let shown = blocks([
            (1, shell("build", "make")),
            (2, shell("other", "git status")),
            (3, approval),
        ]);
        let tool_rows: Vec<_> = shown
            .iter()
            .filter_map(|block| match block {
                Block::Tool { call, summary, .. } => Some((call.id.as_str(), summary.as_str(), &call.input)),
                _ => None,
            })
            .collect();
        assert_eq!(
            tool_rows,
            [
                ("build", command, &later_input),
                ("other", "git status", &json!({ "command": "git status" })),
            ]
        );
    }
}
