//! Previews for calls that must show every change before approval.

use super::{Call, Value, field, json, usable_file_path};
use nexus_session_types::tool_rows::COMMAND_KEYS;

pub(super) fn applies_to(kind: &str) -> bool {
    matches!(kind, "" | "edit" | "delete" | "move" | "execute")
}

pub(super) fn shown_as(call: &Call) -> Option<(String, Value)> {
    let input = usable_input(&call.raw_input);
    let preview = match call.kind.as_str() {
        "execute" => {
            return shell_command(&call.raw_input).or_else(|| input.cloned().map(|input| raw_preview(call, input)));
        }
        "edit" if !replaces_every_occurrence(&call.raw_input) => edits(call, input),
        _ => None,
    };
    preview.or_else(|| {
        let content = &call.content;
        let input = match (input, content.as_slice()) {
            (Some(input), []) => input.clone(),
            (Some(input), content) => json!({ "input": input, "content": content }),
            (None, content) if !content.is_empty() && content.iter().all(|diff| Change::from_diff(diff).is_some()) => {
                json!(content)
            }
            _ => return None,
        };
        Some(raw_preview(call, input))
    })
}

fn raw_preview(call: &Call, input: Value) -> (String, Value) {
    (tool_name(call).into(), input)
}

fn usable_input(input: &Value) -> Option<&Value> {
    let empty = match input {
        Value::Null => true,
        Value::Object(map) => map.is_empty(),
        Value::Array(values) => values.is_empty(),
        Value::String(text) => text.trim().is_empty(),
        _ => false,
    };
    (!empty).then_some(input)
}

pub(super) fn tool_name(call: &Call) -> &str {
    [&call.name, &call.title, &call.kind]
        .into_iter()
        .find(|name| !name.trim().is_empty())
        .map_or("tool", String::as_str)
}

fn replaces_every_occurrence(input: &Value) -> bool {
    let replace_all = |entry: &Value| entry["replaceAll"] == true || entry["replace_all"] == true;
    replace_all(input) || input_changes(input).is_some_and(|changes| changes.iter().any(replace_all))
}

fn shell_command(input: &Value) -> Option<(String, Value)> {
    let fields = input.as_object()?;
    let (key, value) = fields.iter().next()?;
    let command = value.as_str()?;
    (fields.len() == 1 && COMMAND_KEYS.contains(&key.as_str()) && !command.trim().is_empty())
        .then(|| ("Bash".into(), json!({ "command": command })))
}

struct Change<'a> {
    path: &'a str,
    old: Option<&'a str>,
    new: &'a str,
}

impl<'a> Change<'a> {
    fn from_diff(diff: &'a Value) -> Option<Self> {
        if field(diff, "type") != Some("diff") {
            return None;
        }
        let old = match diff.get("oldText") {
            None | Some(Value::Null) => None,
            Some(value) => Some(value.as_str()?),
        };
        Some(Self {
            path: usable_file_path(diff)?,
            old,
            new: field(diff, "newText")?,
        })
    }
}

fn input_changes(input: &Value) -> Option<&Vec<Value>> {
    ["changes", "edits"].iter().find_map(|key| input[*key].as_array())
}

fn edit_count(input: &Value) -> Option<usize> {
    input_changes(input).map(Vec::len).or_else(|| {
        ["oldString", "old_string", "content"]
            .iter()
            .any(|key| input[*key].is_string())
            .then_some(1)
    })
}

fn edits(call: &Call, input: Option<&Value>) -> Option<(String, Value)> {
    if input.is_some_and(|input| edit_count(input) != Some(call.content.len())) {
        return None;
    }
    let changes: Vec<_> = call.content.iter().map(Change::from_diff).collect::<Option<_>>()?;
    let first = changes.first()?;
    let path = first.path;
    if changes.len() == 1 {
        return Some(match first.old {
            Some(old) => (
                "Edit".into(),
                json!({ "file_path": path, "old_string": old, "new_string": first.new }),
            ),
            None => ("Write".into(), json!({ "file_path": path, "content": first.new })),
        });
    }
    if changes.iter().any(|change| change.path != path) {
        return None;
    }
    let edits: Vec<_> = changes
        .iter()
        .map(|change| json!({ "old_string": change.old.unwrap_or(""), "new_string": change.new }))
        .collect();
    Some(("MultiEdit".into(), json!({ "file_path": path, "edits": edits })))
}
