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
    driver.read(
        &json!({
            "jsonrpc": "2.0",
            "id": "permission",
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
fn all_edits_to_one_file_are_in_the_card() {
    let out = ask(
        &mut driver(true),
        json!({
            "toolCallId": "edit",
            "kind": "edit",
            "content": [diff("notes.txt", "first", "one"), diff("notes.txt", "second", "two")]
        }),
    );
    assert_eq!(
        approval(&out),
        Some((
            "MultiEdit",
            &json!({
                "file_path": "notes.txt",
                "edits": [
                    { "old_string": "first", "new_string": "one" },
                    { "old_string": "second", "new_string": "two" }
                ]
            })
        ))
    );
}

#[test]
fn edits_to_several_files_show_the_full_input() {
    let input = json!({ "patch": "--- first.txt\n-before\n+after\n--- second.txt\n-old\n+new" });
    let out = ask(
        &mut driver(true),
        json!({
            "toolCallId": "edit",
            "kind": "edit",
            "name": "apply_patch",
            "title": "Editing two files",
            "content": [diff("first.txt", "before", "after"), diff("second.txt", "old", "new")],
            "rawInput": input
        }),
    );
    assert_eq!(approval(&out), Some(("apply_patch", &input)));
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
        assert_eq!(
            approval(&out),
            Some((
                "Edit",
                &json!({ "file_path": "notes.txt", "old_string": "old", "new_string": expected })
            ))
        );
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
        let out = ask(
            &mut driver(true),
            json!({
                "toolCallId": "edit",
                "kind": "edit",
                "title": "Editing notes.txt",
                "content": [diff("notes.txt", "old", "new")],
                "rawInput": input
            }),
        );
        assert_eq!(approval(&out), Some(("Editing notes.txt", &input)));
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
fn fewer_diffs_than_input_changes_show_the_full_input() {
    let input = json!({
        "filePath": "notes.txt",
        "changes": [
            { "oldString": "old first", "newString": "new first" },
            { "oldString": "old second", "newString": "new second" }
        ]
    });
    let out = ask(
        &mut driver(true),
        json!({
            "toolCallId": "edit",
            "kind": "edit",
            "title": "Editing notes.txt",
            "rawInput": input,
            "content": [diff("notes.txt", "old first", "new first")]
        }),
    );
    assert_eq!(approval(&out), Some(("Editing notes.txt", &input)));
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
fn a_new_turn_does_not_reuse_the_previous_turns_call_preview() {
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
}
