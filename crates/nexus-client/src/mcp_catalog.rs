//! Tool names published by the built-in Nexus MCP server from the Gateway contract.

use std::sync::LazyLock;

/// The built-in server also publishes this local tool.
pub const ASK_TOOL_NAME: &str = "ask";

static TOOL_NAMES: LazyLock<Vec<String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../contract/mcp-tools.json")).expect("mcp-tools.json"));

/// The contract's MCP tool names in catalog order.
pub fn tool_names() -> &'static [String] {
    &TOOL_NAMES
}
