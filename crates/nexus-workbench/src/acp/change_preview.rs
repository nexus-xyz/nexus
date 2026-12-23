//! Previews for calls that must show every change before approval.

use super::{Call, Value, field, json, usable_file_path};
use nexus_session_types::tool_rows::COMMAND_KEYS;

pub(super) fn applies_to(kind: &str) -> bool {
    matches!(kind, "" | "edit" | "delete" | "move" | "execute")
}

pub(super) fn shown_as(call: &Call) -> Option<(String, Value)> {
    let input = usable_input(&call.raw_input);
    if call.kind == "execute" {
        return shell_command(&call.raw_input).or_else(|| input.cloned().map(|input| raw_preview(call, input)));
    }
    let input = match (input, call.content.as_slice()) {
        (Some(input), []) => input.clone(),
        (Some(input), content) => json!({ "input": input, "content": content }),
        (None, content) if !content.is_empty() && content.iter().all(complete_diff) => json!(content),
        _ => return None,
    };
    Some(raw_preview(call, input))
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

fn shell_command(input: &Value) -> Option<(String, Value)> {
    let fields = input.as_object()?;
    let (key, value) = fields.iter().next()?;
    let command = value.as_str()?;
    (fields.len() == 1 && COMMAND_KEYS.contains(&key.as_str()) && !command.trim().is_empty())
        .then(|| ("Bash".into(), json!({ "command": command })))
}

fn complete_diff(diff: &Value) -> bool {
    field(diff, "type") == Some("diff")
        && usable_file_path(diff).is_some()
        && field(diff, "newText").is_some()
        && (diff["oldText"].is_null() || diff["oldText"].is_string())
}
