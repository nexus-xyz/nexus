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
        for (update, new) in [("tool_call", "partial"), ("tool_call_update", "final")] {
            driver.read(
                &json!({
                    "jsonrpc": "2.0",
                    "method": "session/update",
                    "params": {
                        "sessionId": SESSION,
                        "update": {
                            "sessionUpdate": update,
                            "toolCallId": "edit",
                            "kind": "edit",
                            "content": [diff("notes.txt", "old", new)]
                        }
                    }
                })
                .to_string(),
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
