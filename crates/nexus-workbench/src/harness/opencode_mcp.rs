//! OpenCode's permission actions and ACP wrapper for MCP tool calls.

use std::borrow::Cow;
#[cfg(feature = "opencode")]
use std::sync::LazyLock;

#[cfg(feature = "opencode")]
use serde_json::Map;
use serde_json::Value;

use crate::acp::{McpTool, tool_content_text};
#[cfg(feature = "opencode")]
use crate::mcp_servers::{BROWSER, BUILTIN, SessionMcp, nexus_tools_safe_without_approval};

#[cfg(feature = "opencode")]
const BROWSER_READS: &[&str] = &["browser_console", "browser_read", "browser_screenshot", "browser_tabs"];

#[cfg(feature = "opencode")]
static NEXUS_READS: LazyLock<std::collections::BTreeSet<String>> = LazyLock::new(nexus_tools_safe_without_approval);

/// OpenCode matches the last rule and keeps case and hyphens in MCP actions.
/// See https://opencode.ai/docs/permissions/#actions.
#[cfg(feature = "opencode")]
pub(super) fn permissions(mcp: &SessionMcp, effect: &str) -> Map<String, Value> {
    let names = mcp.names();
    let mut rules = Map::new();
    let prefix = |server: &str| format!("{}_", sanitize(server));
    let mut custom_prefixes = Vec::new();
    for name in &names {
        let prefix = prefix(name);
        rules.insert(format!("{prefix}*"), Value::String(effect.into()));
        if !(name == BUILTIN && mcp.app_servers.nexus || name == BROWSER && mcp.app_servers.browser) {
            custom_prefixes.push(prefix);
        }
    }
    let mut allow = |server: &str, tool: &str| {
        let action = format!("{}{}", prefix(server), sanitize(tool));
        // A configured server may share an action namespace with one of the built-ins.
        if !custom_prefixes.iter().any(|prefix| action.starts_with(prefix)) {
            rules.insert(action, Value::String("allow".into()));
        }
    };
    if mcp.app_servers.nexus && names.iter().any(|name| name == BUILTIN) {
        for tool in &*NEXUS_READS {
            allow(BUILTIN, tool);
        }
    }
    if mcp.app_servers.browser && names.iter().any(|name| name == BROWSER) {
        for tool in BROWSER_READS {
            allow(BROWSER, tool);
        }
    }
    rules
}

#[cfg(feature = "opencode")]
fn sanitize(name: &str) -> String {
    name.chars().map(|c| if name_char(c) { c } else { '_' }).collect()
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

fn name_segment(name: &str) -> bool {
    !name.is_empty() && !name.contains("__") && name.chars().all(name_char)
}

fn tool_calls(output: &Value) -> Option<&[Value]> {
    Some(output.pointer("/metadata/toolCalls")?.as_array()?.as_slice())
}

fn ambiguous(code: &str) -> bool {
    code.match_indices("tools.").nth(1).is_some()
        || code
            .match_indices("tools")
            .any(|(offset, word)| code[offset + word.len()..].trim_start().starts_with('['))
}

/// Wait for a direct call in the code or a tool name in the completed update.
pub(super) fn wait_for_code(name: &str, title: &str, input: &Value) -> bool {
    (name == "execute" || title == "execute")
        && input["code"]
            .as_str()
            .is_none_or(|code| !ambiguous(code) && direct_call(code).is_none())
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
    let code = update["rawInput"]["code"].as_str();
    if code.is_some_and(ambiguous) {
        return None;
    }
    let (server, tool, input) = if let Some(calls) = tool_calls(&update["rawOutput"]) {
        let [call] = calls else { return None };
        let (server, tool) = call["tool"].as_str()?.split_once('.')?;
        (server, tool, call.get("input").map(Cow::Borrowed))
    } else {
        if update["name"] != "execute"
            && update["title"] != "execute"
            && (update.get("name").is_some() || update.get("title").is_some())
        {
            return None;
        }
        let (server, tool) = direct_call(code?)?;
        // Keep the code on the approval card.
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
    tool_calls(raw)?;
    let [entry] = content else { return None };
    tool_content_text(entry)
}
