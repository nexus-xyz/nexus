use super::{ACP_PROFILE, Driver, Out, Profile, SESSION, Value, WbEvent, json, opened, sent, start};
use crate::driver::Protocol;

fn driver(lists_every_change: bool) -> Driver {
    let mut driver = Driver::new(
        &start(),
        Profile {
            lists_every_change,
            ..ACP_PROFILE
        },
    );
    opened(&mut driver);
    driver
}

fn diff(path: &str, old: &str, new: &str) -> Value {
    json!({ "type": "diff", "path": path, "oldText": old, "newText": new })
}

fn ask(driver: &mut Driver, tool_call: Value) -> Vec<Out> {
    ask_with_id(driver, "permission", tool_call)
}

fn ask_with_id(driver: &mut Driver, id: &str, tool_call: Value) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "session/request_permission",
            "params": {
                "sessionId": SESSION,
                "toolCall": tool_call,
                "options": [
                    { "kind": "allow_once", "optionId": "allow", "name": "Allow" },
                    { "kind": "reject_once", "optionId": "deny", "name": "Deny" }
                ]
            }
        })
        .to_string(),
    )
}

fn update(driver: &mut Driver, update: Value) -> Vec<Out> {
    driver.read(
        &json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": { "sessionId": SESSION, "update": update }
        })
        .to_string(),
    )
}

fn approval(out: &[Out]) -> Option<(&str, &Value)> {
    out.iter().find_map(|out| match out {
        Out::Event(WbEvent::Approval { tool, input, .. }) => Some((tool.as_str(), input)),
        _ => None,
    })
}

#[test]
fn the_transcript_keeps_its_edit_row_and_the_card_shows_both_diffs() {
    let input = json!({
        "filePath": "notes.txt",
        "changes": [
            {"oldString": "first", "newString": "one"},
            {"oldString": "second", "newString": "two"}
        ]
    });
    let content = json!([diff("notes.txt", "first", "one"), diff("notes.txt", "second", "two")]);
    let mut driver = driver(true);
    let row = update(
        &mut driver,
        json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "edit",
            "kind": "edit",
            "title": "Editing notes.txt",
            "rawInput": input,
            "content": content
        }),
    );
    assert!(row.iter().any(|event| matches!(
        event,
        Out::Event(WbEvent::Tool { id, name, input, .. })
            if id == "edit" && name == "Edit"
                && input == &json!({ "file_path": "notes.txt", "old_string": "first", "new_string": "one" })
    )));
    let out = ask(&mut driver, json!({"toolCallId": "edit"}));
    assert_eq!(
        approval(&out),
        Some(("Editing notes.txt", &json!({ "input": input, "content": content })))
    );
}

#[test]
fn edits_to_several_files_show_the_full_input() {
    let input = json!({ "patch": "--- first.txt\n-before\n+after\n--- second.txt\n-old\n+new" });
    let content = json!([diff("first.txt", "before", "after"), diff("second.txt", "old", "new")]);
    let out = ask(
        &mut driver(true),
        json!({
            "toolCallId": "edit",
            "kind": "edit",
            "name": "apply_patch",
            "title": "Editing two files",
            "content": content,
            "rawInput": input
        }),
    );
    assert_eq!(
        approval(&out),
        Some(("apply_patch", &json!({ "input": input, "content": content })))
    );
}

#[test]
fn an_incomplete_preview_cancels_the_request_and_explains_why() {
    let mut driver = driver(true);
    let out = ask(
        &mut driver,
        json!({
            "toolCallId": "edit",
            "kind": "edit",
            "content": [diff("notes.txt", "old", "new"), { "type": "terminal", "terminalId": "1" }],
            "rawInput": {}
        }),
    );
    assert!(approval(&out).is_none());
    assert_eq!(
        sent(&out),
        [json!({ "jsonrpc": "2.0", "id": "permission", "result": { "outcome": { "outcome": "cancelled" } } })]
    );
    assert!(out.iter().any(|out| matches!(
        out,
        Out::Event(WbEvent::Notice { text, .. }) if text.contains("enough information")
    )));
    assert!(driver.asking.is_empty());
    assert!(!driver.open_calls.contains("edit"));
}

#[test]
fn the_card_uses_the_latest_edit_when_the_ask_omits_content() {
    for (lists_every_change, expected) in [(true, "final"), (false, "partial")] {
        let mut driver = driver(lists_every_change);
        for (frame, new) in [("tool_call", "partial"), ("tool_call_update", "final")] {
            update(
                &mut driver,
                json!({
                    "sessionUpdate": frame,
                    "toolCallId": "edit",
                    "kind": "edit",
                    "content": [diff("notes.txt", "old", new)]
                }),
            );
        }
        let out = ask(&mut driver, json!({ "toolCallId": "edit" }));
        let (tool, input) = if lists_every_change {
            ("edit", json!([diff("notes.txt", "old", expected)]))
        } else {
            (
                "Edit",
                json!({ "file_path": "notes.txt", "old_string": "old", "new_string": expected }),
            )
        };
        assert_eq!(approval(&out), Some((tool, &input)));
    }
}

#[test]
fn a_profile_without_the_flag_shows_the_first_diff_of_a_batch() {
    let out = ask(
        &mut driver(false),
        json!({
            "toolCallId": "edit",
            "kind": "edit",
            "content": [diff("notes.txt", "first", "one"), diff("notes.txt", "second", "two")]
        }),
    );
    assert_eq!(
        approval(&out),
        Some((
            "Edit",
            &json!({ "file_path": "notes.txt", "old_string": "first", "new_string": "one" })
        ))
    );
}

#[test]
fn replacing_every_occurrence_shows_the_raw_input() {
    for input in [
        json!({ "filePath": "notes.txt", "oldString": "old", "newString": "new", "replaceAll": true }),
        json!({
            "file_path": "notes.txt",
            "changes": [
                { "old_string": "old", "new_string": "new", "replace_all": false },
                { "old_string": "second", "new_string": "two", "replace_all": true }
            ]
        }),
    ] {
        let content = json!([diff("notes.txt", "old", "new")]);
        let out = ask(
            &mut driver(true),
            json!({
                "toolCallId": "edit",
                "kind": "edit",
                "title": "Editing notes.txt",
                "content": content,
                "rawInput": input
            }),
        );
        assert_eq!(
            approval(&out),
            Some(("Editing notes.txt", &json!({ "input": input, "content": content })))
        );
    }
}

#[test]
fn process_input_is_shown_under_its_own_title() {
    for input in [
        json!({ "processId": "process-fixture", "text": "sample input\n" }),
        json!({ "command": "cat", "cwd": "/work/other" }),
    ] {
        let out = ask(
            &mut driver(true),
            json!({
                "toolCallId": "process",
                "kind": "execute",
                "title": "Process request",
                "rawInput": input
            }),
        );
        assert_eq!(approval(&out), Some(("Process request", &input)));
    }
    let out = ask(
        &mut driver(true),
        json!({
            "toolCallId": "shell",
            "kind": "execute",
            "title": "Run cat",
            "rawInput": { "command": "cat" }
        }),
    );
    assert_eq!(approval(&out), Some(("Bash", &json!({ "command": "cat" }))));
}

#[test]
fn a_count_mismatch_shows_the_raw_input_and_every_diff() {
    let change = json!({ "oldString": "old first", "newString": "new first" });
    let first = diff("notes.txt", "old first", "new first");
    let second = diff("notes.txt", "old second", "new second");
    for (changes, content) in [
        (json!([change]), json!([first, second])),
        (
            json!([change, { "oldString": "old second", "newString": "new second" }]),
            json!([first]),
        ),
    ] {
        let input = json!({ "filePath": "notes.txt", "changes": changes });
        let out = ask(
            &mut driver(true),
            json!({
                "toolCallId": "edit",
                "kind": "edit",
                "title": "Editing notes.txt",
                "rawInput": input,
                "content": content
            }),
        );
        assert_eq!(
            approval(&out),
            Some(("Editing notes.txt", &json!({ "input": input, "content": content })))
        );
    }
}

#[test]
fn changing_an_edit_cancels_the_pending_approval() {
    let mut driver = driver(true);
    let out = ask(
        &mut driver,
        json!({
            "toolCallId": "edit",
            "kind": "edit",
            "content": [diff("notes.txt", "old first", "new first")]
        }),
    );
    let request_id = out
        .iter()
        .find_map(|event| match event {
            Out::Event(WbEvent::Approval { request_id, .. }) => Some(request_id),
            _ => None,
        })
        .expect("initial approval");
    let status = update(
        &mut driver,
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "edit", "status": "pending"}),
    );
    assert!(sent(&status).is_empty());
    assert!(driver.asking.contains_key(request_id));
    let out = update(
        &mut driver,
        json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "edit",
            "content": [diff("notes.txt", "old first", "new first"), diff("notes.txt", "old second", "new second")]
        }),
    );
    assert_eq!(sent(&out)[0]["result"]["outcome"]["outcome"], "cancelled");
    assert!(
        out.iter()
            .any(|event| matches!(event, Out::Cancelled { request_id: id } if id == request_id))
    );
    assert!(driver.resolve_approval(request_id, true, None).is_empty());
}

#[test]
fn a_delete_without_a_target_cancels_the_request() {
    let out = ask(
        &mut driver(true),
        json!({"toolCallId": "delete", "kind": "delete", "title": "Delete file", "rawInput": {}}),
    );
    assert!(approval(&out).is_none());
    assert_eq!(sent(&out)[0]["result"]["outcome"]["outcome"], "cancelled");
}

#[test]
fn a_late_result_keeps_its_original_tool_but_its_preview_expires() {
    use crate::driver::Say;

    let mut driver = driver(true);
    let prompt = driver.say(Say::User {
        text: "First turn".into(),
        images: Vec::new(),
    });
    let prompt = sent(&prompt)
        .into_iter()
        .find(|request| request["method"] == "session/prompt")
        .expect("first prompt");
    let out = ask(
        &mut driver,
        json!({
            "toolCallId": "edit",
            "kind": "edit",
            "rawOutput": "saved output",
            "content": [diff("notes.txt", "old", "new")]
        }),
    );
    assert!(approval(&out).is_some());
    let ended = driver.read(
        &json!({
            "jsonrpc": "2.0",
            "id": prompt["id"],
            "result": { "stopReason": "end_turn" }
        })
        .to_string(),
    );
    assert_eq!(sent(&ended)[0]["result"]["outcome"]["outcome"], "cancelled");
    driver.say(Say::User {
        text: "Next turn".into(),
        images: Vec::new(),
    });
    let out = ask(&mut driver, json!({"toolCallId": "edit"}));
    assert!(approval(&out).is_none());
    assert_eq!(sent(&out)[0]["result"]["outcome"]["outcome"], "cancelled");
    let late = update(
        &mut driver,
        json!({"sessionUpdate": "tool_call_update", "toolCallId": "edit", "status": "completed"}),
    );
    assert!(
        !late
            .iter()
            .any(|event| matches!(event, Out::Event(WbEvent::Tool { .. })))
    );
    assert!(late.iter().any(|event| matches!(
        event,
        Out::Event(WbEvent::ToolResult { id, output, .. }) if id == "edit" && output == "saved output"
    )));
}

#[test]
fn new_input_without_content_does_not_reuse_the_earlier_diff() {
    let mut driver = driver(true);
    let first_input = json!({"filePath": "notes.txt", "oldString": "old", "newString": "first"});
    let first_diff = json!([diff("notes.txt", "old", "first")]);
    let first = ask(
        &mut driver,
        json!({
            "toolCallId": "edit",
            "kind": "edit",
            "title": "Editing notes.txt",
            "rawInput": first_input,
            "content": first_diff
        }),
    );
    assert_eq!(
        approval(&first),
        Some((
            "Editing notes.txt",
            &json!({ "input": first_input, "content": first_diff })
        ))
    );
    let input = json!({ "filePath": "notes.txt", "oldString": "old", "newString": "second" });
    let changed = update(
        &mut driver,
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "edit", "rawInput": input }),
    );
    assert_eq!(sent(&changed)[0]["result"]["outcome"]["outcome"], "cancelled");
    let second = ask(&mut driver, json!({"toolCallId": "edit"}));
    assert_eq!(approval(&second), Some(("Editing notes.txt", &input)));
}

#[test]
fn a_second_mcp_ask_replaces_the_first_and_a_later_update_expires_it() {
    let mut driver = driver(true);
    driver.profile.mcp_tool_name = Some(|update, _| {
        update["name"].as_str().map(|name| super::McpTool {
            name: name.to_owned(),
            input: update.get("rawInput").map(std::borrow::Cow::Borrowed),
        })
    });
    let name = "mcp__docs__get_page";
    let input = json!({ "id": "first" });
    let out = ask(
        &mut driver,
        json!({ "toolCallId": "mcp", "kind": "other", "name": name, "rawInput": input }),
    );
    assert_eq!(approval(&out), Some((name, &input)));
    let second = ask_with_id(&mut driver, "second", json!({"toolCallId": "mcp"}));
    let cancelled = &sent(&second)[0];
    assert_eq!(cancelled["id"], "permission");
    assert_eq!(cancelled["result"]["outcome"]["outcome"], "cancelled");
    assert_eq!(approval(&second), Some((name, &input)));
    assert_eq!(driver.asking.len(), 1);
    let repeat = update(
        &mut driver,
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "mcp", "rawInput": input }),
    );
    let cancelled = &sent(&repeat)[0];
    assert_eq!(cancelled["id"], "second");
    assert_eq!(cancelled["result"]["outcome"]["outcome"], "cancelled");
    assert!(driver.asking.is_empty());
}
