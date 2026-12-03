//! Grok's ACP wrappers for MCP calls, arguments, and results.

use std::borrow::Cow;

use crate::acp::McpTool;
use serde_json::{Value, json};

/// Grok's use_tool takes the qualified catalog name, including for Nexus's own tools.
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

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && !segment.contains("__")
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn mcp_name(server: &str, tool: &str, launched: Option<&[String]>) -> Option<String> {
    (valid_segment(server)
        && valid_segment(tool)
        && !server.ends_with('_')
        && !tool.starts_with('_')
        && launched.is_none_or(|servers| servers.iter().any(|name| name == server)))
    .then(|| format!("mcp__{server}__{tool}"))
}

/// A qualified name has one unambiguous separator so browser routing can recover the server and tool.
fn qualified_name(name: &str, launched: Option<&[String]>) -> Option<String> {
    let (server, tool) = name.split_once("__")?;
    mcp_name(server, tool, launched)
}

/// Grok 1.0.100 reports `use_tool` before it sends the qualified title or MCP result.
pub(super) fn tool_name<'a>(update: &'a Value, servers: &[String]) -> Option<McpTool<'a>> {
    let kind = update["kind"].as_str();
    if kind == Some("execute") {
        return None;
    }
    let input = &update["rawInput"];
    let output = &update["rawOutput"];
    let wrapped = input["variant"] == "UseTool" || update["_meta"]["x.ai/tool"]["name"] == "use_tool";
    let mcp_result = output["type"] == "MCP";
    let launched = (!(wrapped || mcp_result)).then_some(servers);
    let title = (kind == Some("other")).then(|| update["title"].as_str()).flatten();
    let name = [input["tool_name"].as_str(), title, update["name"].as_str()]
        .into_iter()
        .flatten()
        .find_map(|name| qualified_name(name, launched))
        .or_else(|| {
            let server = output["server_name"].as_str()?;
            let tool = output["tool_name"].as_str()?;
            mcp_name(server, tool, launched)
        })?;
    let input = input.get("tool_input").map(Cow::Borrowed).or_else(|| {
        (input.is_object() && (wrapped || input.get("tool_name").is_some())).then(|| Cow::Owned(json!({})))
    });
    Some(McpTool { name, input })
}

/// Reads MCP OkayOutput and the message from tool_execution_failed.
/// Keep the original MCP text as the first content block when Grok appends a compact JSON object.
/// Page links read that first block to find the server's page answer.
pub(super) fn tool_output(raw: &Value) -> Option<Cow<'_, str>> {
    if raw["type"].as_str() == Some("MCP") {
        let output = raw.pointer("/output/OkayOutput")?.as_str()?;
        if let Some((text, tail)) = output.trim_end().rsplit_once('\n')
            && !text.is_empty()
            && serde_json::from_str::<serde_json::Map<String, Value>>(tail).is_ok()
        {
            return Some(Cow::Owned(
                json!([
                    {"type":"text","text":text},
                    {"type":"text","text":tail},
                ])
                .to_string(),
            ));
        }
        Some(Cow::Borrowed(output))
    } else if raw["error"].as_str() == Some("tool_execution_failed") {
        raw["message"].as_str().map(Cow::Borrowed)
    } else {
        None
    }
}
