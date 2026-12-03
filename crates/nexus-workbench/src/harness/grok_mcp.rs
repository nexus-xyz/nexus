use serde_json::Value;

use crate::acp::McpTool;

pub(super) fn instructions(mut text: String) -> String {
    for tool in [
        "createPage",
        "writePageVersion",
        "getPageSource",
        "getDesignSystem",
        "checkPage",
        "getPage",
    ] {
        text = text.replace(&format!("`{tool}`"), &format!("`nexus__{tool}`"));
    }
    for tool in [
        "browser_open",
        "browser_read",
        "browser_click",
        "browser_type",
        "browser_screenshot",
        "browser_bypass",
    ] {
        text = text.replace(tool, &format!("nexus_browser__{tool}"));
    }
    format!(
        "Use search_tool to discover MCP tools. Pass the full `server__tool` name to use_tool. \
         Nexus tools use `nexus__<tool>` and browser tools use `nexus_browser__<tool>`.\n\n{text}"
    )
}

fn valid_tool(tool: &str) -> bool {
    !tool.is_empty()
        && !tool.contains("__")
        && tool
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn qualified_name(name: &str, servers: &[String]) -> Option<String> {
    let (_, tool) = servers
        .iter()
        .filter_map(|server| Some((server, name.strip_prefix(server.as_str())?.strip_prefix("__")?)))
        .max_by_key(|(server, _)| server.len())?;
    valid_tool(tool).then(|| format!("mcp__{name}"))
}

/// Grok 1.0.100 reports `use_tool` before it sends the qualified title or MCP result.
pub(super) fn tool_name<'a>(update: &'a Value, servers: &[String]) -> Option<McpTool<'a>> {
    if update["kind"].as_str() == Some("execute") {
        return None;
    }
    let input = &update["rawInput"];
    let output = &update["rawOutput"];
    let name = [&input["tool_name"], &update["title"], &update["name"]]
        .into_iter()
        .filter_map(Value::as_str)
        .find_map(|name| qualified_name(name, servers))
        .or_else(|| {
            let server = output["server_name"].as_str()?;
            let tool = output["tool_name"].as_str()?;
            (valid_tool(tool) && servers.iter().any(|launched| launched == server))
                .then(|| format!("mcp__{server}__{tool}"))
        })?;
    Some(McpTool {
        name,
        input: input.get("tool_input"),
    })
}

pub(super) fn tool_output(raw: &Value) -> Option<&str> {
    if raw["type"].as_str() == Some("MCP") {
        raw.pointer("/output/OkayOutput")?.as_str()
    } else if raw["error"].as_str() == Some("tool_execution_failed") {
        raw["message"].as_str()
    } else {
        None
    }
}
