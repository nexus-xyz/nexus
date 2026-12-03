//! OpenCode's permission actions and ACP wrapper for MCP tool calls.

use std::borrow::Cow;
use std::sync::LazyLock;

use serde_json::Value;

use crate::acp::{McpTool, tool_content_text};
use crate::mcp_servers::{BROWSER, BUILTIN};

static READ_ONLY_ACTIONS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let memory = nexus_agent_memory::tools::definitions();
    let browser = crate::browser_routing::tool_definitions();
    let read_only = |tool: &Value| tool["annotations"]["readOnlyHint"] == true;
    nexus_client::mcp_catalog::read_only_tool_names()
        .map(|name| action(BUILTIN, name))
        .chain(
            memory
                .iter()
                .filter(|tool| read_only(tool))
                .filter_map(|tool| tool["name"].as_str())
                .map(|name| action(BUILTIN, name)),
        )
        .chain(
            browser
                .iter()
                .filter(|tool| read_only(tool))
                .filter_map(|tool| tool["name"].as_str())
                .map(|name| action(BROWSER, name)),
        )
        .collect()
});

pub(super) fn read_only_actions() -> &'static [String] {
    &READ_ONLY_ACTIONS
}

/// OpenCode keeps letters, digits, underscores and hyphens in MCP permission actions.
/// See https://opencode.ai/docs/permissions/#actions.
fn action(server: &str, tool: &str) -> String {
    format!("{server}_{tool}")
        .chars()
        .map(|c| if name_char(c) { c } else { '_' })
        .collect()
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

fn name_segment(name: &str) -> bool {
    !name.is_empty() && !name.contains("__") && name.chars().all(name_char)
}

fn first_call(output: &Value) -> Option<&Value> {
    output.pointer("/metadata/toolCalls/0")
}

/// Wait for a direct call in the code or a tool name in the completed update.
pub(super) fn wait_for_code(name: &str, title: &str, input: &Value) -> bool {
    (name == "execute" || title == "execute") && input["code"].as_str().and_then(direct_call).is_none()
}

fn direct_call(code: &str) -> Option<(&str, &str)> {
    code.match_indices("tools.").find_map(|(offset, prefix)| {
        if code[..offset].ends_with(|c| name_char(c) || c == '.') {
            return None;
        }
        let call = &code[offset + prefix.len()..];
        let (server, rest) = call.split_once('.')?;
        let (tool, _) = rest.split_once('(')?;
        let tool = tool.trim_end();
        (name_segment(server) && name_segment(tool)).then_some((server, tool))
    })
}

pub(super) fn tool_name<'a>(update: &'a Value, servers: &[String]) -> Option<McpTool<'a>> {
    if update["kind"] == "execute" {
        return None;
    }
    let (server, tool, input) = if let Some(call) = first_call(&update["rawOutput"]) {
        let (server, tool) = call["tool"].as_str()?.split_once('.')?;
        (server, tool, call.get("input").map(Cow::Borrowed))
    } else {
        if update["name"] != "execute"
            && update["title"] != "execute"
            && (update.get("name").is_some() || update.get("title").is_some())
        {
            return None;
        }
        let (server, tool) = direct_call(update["rawInput"]["code"].as_str()?)?;
        // The whole code belongs on the approval card, including calls after the first.
        (server, tool, None)
    };
    if !name_segment(server)
        || !name_segment(tool)
        || server.ends_with('_')
        || tool.starts_with('_')
        || !servers.iter().any(|name| name == server)
    {
        return None;
    }
    Some(McpTool {
        name: format!("mcp__{server}__{tool}"),
        input,
    })
}

/// Execute puts its call metadata in rawOutput and the result text in ACP content.
pub(super) fn tool_output<'a>(raw: &Value, content: &'a [Value]) -> Option<&'a str> {
    first_call(raw)?;
    let [entry] = content else { return None };
    tool_content_text(entry)
}
