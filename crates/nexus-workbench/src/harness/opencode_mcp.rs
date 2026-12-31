//! OpenCode's permission actions and ACP wrapper for MCP tool calls.

use std::borrow::Cow;

#[cfg(feature = "opencode")]
use serde_json::Map;
use serde_json::Value;

use crate::acp::{McpTool, mcp_name_segment, tool_content_text};
#[cfg(feature = "opencode")]
use crate::event::PermissionMode;
#[cfg(feature = "opencode")]
use crate::mcp_servers::SessionMcp;

/// OpenCode matches the last rule and keeps case and hyphens in MCP actions.
/// See https://opencode.ai/docs/permissions/#actions.
/// Every tool of Nexus's own servers is allowed in every mode: Nexus decides each call by the session's mode
/// ([`crate::nexus_tools`]), and refuses changes in Plan. Each other server's tools follow `mode`.
#[cfg(feature = "opencode")]
pub(super) fn permissions(mcp: &SessionMcp, mode: PermissionMode) -> Map<String, Value> {
    let effect = super::opencode::mcp_effect(mode);
    let nexus = crate::nexus_tools::delivered(mcp);
    let mut rules = Map::new();
    let prefix = |server: &str| format!("{}_", sanitize(server));
    let mut custom_prefixes = Vec::new();
    for name in mcp.names() {
        let prefix = prefix(&name);
        rules.insert(format!("{prefix}*"), Value::String(effect.into()));
        if !nexus.iter().any(|(server, _)| *server == name) {
            custom_prefixes.push(prefix);
        }
    }
    for (server, tools) in nexus {
        for tool in tools {
            let action = format!("{}{}", prefix(server), sanitize(&tool));
            // A configured server may share an action namespace with one of Nexus's.
            if !custom_prefixes.iter().any(|prefix| action.starts_with(prefix)) {
                rules.insert(action, Value::String("allow".into()));
            }
        }
    }
    rules
}

pub(super) fn app_server_name(name: &str) -> bool {
    let name = sanitize(name).to_ascii_lowercase();
    name == crate::orchestra::SERVER
        || name
            .strip_prefix(crate::orchestra::SERVER)
            .is_some_and(|suffix| suffix.starts_with('_'))
}

fn sanitize(name: &str) -> String {
    name.chars().map(|c| if name_char(c) { c } else { '_' }).collect()
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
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
    if !mcp_name_segment(server)
        || !mcp_name_segment(tool)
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
