//! Fold each call's reports into the input shown in the transcript and permission request.

use super::{Call, McpTool, Profile, Value, json};
use crate::tool_rows::{COMMAND_KEYS, shell_input};

pub(super) struct Report {
    pub(super) input: Option<Value>,
    pub(super) mcp: Option<McpTool<'static>>,
    pub(super) execute: bool,
}

pub(super) fn nonempty(input: &Value) -> bool {
    !(input.is_null()
        || input.as_object().is_some_and(serde_json::Map::is_empty)
        || input.as_str().is_some_and(|text| text.trim().is_empty()))
}

/// A newer report replaces an earlier one only if it carries all its execution fields unchanged.
fn contains(later: &Value, earlier: &Value) -> bool {
    earlier == later
        || earlier
            .as_object()
            .zip(later.as_object())
            .is_some_and(|(earlier, later)| {
                earlier.iter().all(|(key, value)| {
                    matches!(key.as_str(), "description" | "timeout") || later.get(key) == Some(value)
                })
            })
}

fn distinct(inputs: impl Iterator<Item = Value>) -> Vec<Value> {
    let mut retained = Vec::new();
    for input in inputs {
        retained.retain(|earlier| !contains(&input, earlier));
        retained.push(input);
    }
    retained
}

fn explicit_command(input: &Value) -> bool {
    COMMAND_KEYS.iter().any(|key| input.get(*key).is_some())
}

fn reported_input(mut reports: Vec<Value>, command: bool) -> Value {
    let Some(last) = reports.pop() else {
        return if command { json!({}) } else { Value::Null };
    };
    let current = if command {
        shell_input(&last).unwrap_or(last)
    } else {
        last
    };
    if reports.is_empty() {
        return current;
    }
    let projected_command = command.then(|| current.get("command").cloned()).flatten();
    reports.push(current);
    let mut input = json!({"currentReport": reports.len(), "reportedInputs": reports});
    if let Some(command) = projected_command {
        input["command"] = command;
    }
    if let crate::tool_rows::RequestFolder::Reported(folder) = crate::tool_rows::request_folder(&input) {
        input["cwd"] = json!(folder);
    }
    input
}

/// Combine independently reported wrapper fields only to identify the tool.
fn partial_wrapper(call: &Call, profile: &Profile, servers: &[String]) -> Option<String> {
    if call.name != "call_mcp_tool" {
        return None;
    }
    let agreed = |key: &str| {
        let mut values = call
            .reports
            .iter()
            .filter_map(|report| report.input.as_ref()?.get(key)?.as_str());
        let value = values.next()?;
        values.all(|other| value == other).then_some(value)
    };
    let frame = json!({"name": call.name, "rawInput": {
        "ServerName": agreed("ServerName")?, "ToolName": agreed("ToolName")?,
    }});
    profile.mcp_tool_name?(&frame, servers)
        .map(|tool| tool.name)
        .filter(|name| name.starts_with("mcp__"))
}

fn plain_mcp_input(tool: &McpTool<'_>, report: &Value) -> Option<Value> {
    let args = tool.input.as_deref()?;
    let envelope = if report.get("Arguments") == Some(args) {
        &["ServerName", "ToolName", "Arguments"][..]
    } else if report.get("tool_input") == Some(args)
        || (report["variant"] == "UseTool" && report.get("tool_input").is_none() && args == &json!({}))
    {
        &["variant", "tool_name", "tool_input"][..]
    } else {
        return None;
    };
    report
        .as_object()?
        .keys()
        .all(|key| envelope.contains(&key.as_str()))
        .then(|| args.clone())
}

/// Present a command or an MCP call from all reports that existed when the event was emitted.
pub(super) fn reconcile(call: &Call, profile: &Profile, servers: &[String], approval: bool) -> Option<(String, Value)> {
    let name = call
        .reports
        .iter()
        .rev()
        .filter_map(|report| report.mcp.as_ref())
        .find(|tool| tool.name.starts_with("mcp__"));
    let partial = name
        .is_none()
        .then(|| partial_wrapper(call, profile, servers))
        .flatten();
    let wrapped = call.result_wrapper.is_some() || call.name == "call_mcp_tool";
    let mcp = wrapped || name.is_some() || partial.is_some();
    let inputs = || call.reports.iter().filter_map(|report| report.input.as_ref());
    let explicit = inputs().any(explicit_command);
    let execute = call.kind == "execute" || call.reports.iter().any(|report| report.execute);
    let command = explicit || (execute && !mcp);
    let reports = distinct(inputs().map(|input| {
        if command && let Some(text) = input.as_str() {
            json!({"command": text})
        } else {
            input.clone()
        }
    }));
    if command {
        return Some(("Bash".into(), reported_input(reports, true)));
    }
    if let Some(wrapper) = call.result_wrapper {
        if !approval && let Some(name) = &call.mcp_name {
            let input = if reports.len() <= 1 {
                call.mcp_input.clone().unwrap_or_else(|| reported_input(reports, false))
            } else {
                reported_input(reports, false)
            };
            return Some((name.clone(), input));
        }
        return Some((wrapper.into(), reported_input(reports, false)));
    }
    if let Some(tool) = name {
        let plain = if let [report] = reports.as_slice() {
            plain_mcp_input(tool, report)
        } else if reports.is_empty() {
            tool.input.as_deref().cloned()
        } else {
            None
        };
        let input = plain.unwrap_or_else(|| reported_input(reports, false));
        return Some((tool.name.clone(), input));
    }
    partial
        .or_else(|| wrapped.then(|| call.name.clone()))
        .map(|name| (name, reported_input(reports, false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_report_orders_preserve_each_input_or_its_later_replacement() {
        let fixtures = [
            (json!({}), false),
            (json!({"command":"make"}), false),
            (json!({"command":"make","args":["check"],"cwd":"/work"}), false),
            (json!({"command":"make","args":["test"],"cwd":"/other"}), true),
            (json!({"args":["check"]}), false),
            (
                json!({"ServerName":"fixture","ToolName":"lookup","Arguments":{"text":"fixture"}}),
                true,
            ),
        ];
        let profile = crate::harness::antigravity::ACP_PROFILE;
        for first in &fixtures {
            for last in std::iter::once(None).chain(fixtures.iter().map(Some)) {
                for middle in std::iter::once(None).chain(fixtures.iter().map(Some)) {
                    let sequence: Vec<_> = [Some(first), middle, last].into_iter().flatten().collect();
                    let mut call = Call {
                        kind: "execute".into(),
                        ..Default::default()
                    };
                    for (input, execute) in &sequence {
                        if !nonempty(input) {
                            continue;
                        }
                        let mcp = input.get("ServerName").map(|_| {
                            call.name = "call_mcp_tool".into();
                            McpTool {
                                name: "mcp__fixture__lookup".into(),
                                input: None,
                            }
                        });
                        call.reports.push(Report {
                            input: Some(input.clone()),
                            mcp,
                            execute: *execute,
                        });
                    }
                    let (_, actual) = reconcile(&call, &profile, &[], true).expect("typed command or MCP");
                    let displayed: Vec<&Value> = actual["reportedInputs"]
                        .as_array()
                        .map_or_else(|| vec![&actual], |reports| reports.iter().collect());
                    let covers = |later: &Value, earlier: &Value| {
                        earlier
                            .as_object()
                            .expect("fixture report object")
                            .iter()
                            .all(|(key, value)| later.get(key) == Some(value))
                    };
                    for (index, (input, _)) in sequence.iter().enumerate() {
                        if nonempty(input) {
                            assert!(
                                displayed.iter().any(|report| covers(report, input))
                                    || sequence[index + 1..].iter().any(|(later, _)| covers(later, input)),
                                "{input} missing from {actual} for {sequence:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}
