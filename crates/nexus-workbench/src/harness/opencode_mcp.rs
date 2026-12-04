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

/// The tool actions the OpenCode opt-in permits when Nexus adds the server.
#[cfg(feature = "opencode")]
pub fn opencode_read_actions() -> impl Iterator<Item = String> {
    read_actions().map(|(_, action)| action)
}

#[cfg(feature = "opencode")]
fn read_actions() -> impl Iterator<Item = (&'static str, String)> {
    NEXUS_READS
        .iter()
        .map(|tool| (BUILTIN, tool.as_str()))
        .chain(BROWSER_READS.iter().map(|tool| (BROWSER, *tool)))
        .map(|(server, tool)| (server, format!("{}_{}", sanitize(server), sanitize(tool))))
}

/// OpenCode matches the last rule and keeps case and hyphens in MCP actions.
/// See https://opencode.ai/docs/permissions/#actions.
#[cfg(feature = "opencode")]
pub(super) fn permissions(mcp: &SessionMcp, effect: &str, allow_reads: bool) -> Map<String, Value> {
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
    if allow_reads {
        let builtin = mcp.app_servers.nexus && names.iter().any(|name| name == BUILTIN);
        let browser = mcp.app_servers.browser && names.iter().any(|name| name == BROWSER);
        for (server, action) in read_actions() {
            let delivered = (server == BUILTIN && builtin) || (server == BROWSER && browser);
            // A configured server may share an action namespace with one of the built-ins.
            if delivered && !custom_prefixes.iter().any(|prefix| action.starts_with(prefix)) {
                rules.insert(action, Value::String("allow".into()));
            }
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

pub(super) fn tool_name<'a>(update: &'a Value, servers: &[String]) -> Option<McpTool<'a>> {
    if update["kind"] == "execute" {
        return None;
    }
    let [call] = tool_calls(&update["rawOutput"])? else {
        return None;
    };
    let (server, tool) = call["tool"].as_str()?.split_once('.')?;
    let input = call.get("input").map(Cow::Borrowed);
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
