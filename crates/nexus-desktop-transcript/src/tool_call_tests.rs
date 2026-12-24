use super::*;
use core::prelude::v1::test;
use serde_json::json;

fn call(input: serde_json::Value) -> ToolCall {
    ToolCall {
        id: "c".into(),
        input,
        output: None,
    }
}

#[test]
fn an_edit_counts_only_the_lines_it_changes() {
    let edit = call(json!({ "old_string": "a\nb\nc", "new_string": "a\nB\nd\nc" }));
    assert_eq!(edit_counts("Edit", &edit), Some((2, 1)));
    let write = call(json!({ "content": "one\ntwo" }));
    assert_eq!(edit_counts("Write", &write), Some((2, 0)));
    // A call that changes no file has no count, and neither has an edit that changes nothing.
    assert_eq!(edit_counts("Bash", &call(json!({ "command": "ls" }))), None);
    let same = call(json!({ "old_string": "a", "new_string": "a" }));
    assert_eq!(edit_counts("Edit", &same), None);
}
