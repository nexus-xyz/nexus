//! Tool names published by the built-in Nexus MCP server from the Gateway contract.

use std::sync::LazyLock;

static TOOL_NAMES: LazyLock<Vec<String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../contract/mcp-tools.json")).expect("mcp-tools.json"));

/// The contract's MCP tool names in catalog order.
pub fn tool_names() -> &'static [String] {
    &TOOL_NAMES
}
