//! Tool names published by the built-in Nexus MCP server from the Gateway contract.

use std::sync::LazyLock;

use serde_json::Value;

use crate::Method;

/// The built-in server also publishes this local tool.
pub const ASK_TOOL_NAME: &str = "ask";

static TOOL_NAMES: LazyLock<Vec<String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../contract/mcp-tools.json")).expect("mcp-tools.json"));

pub(crate) static CONTRACT: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../contract/openapi.json")).expect("openapi.json"));

/// The contract's MCP tool names in catalog order.
pub fn tool_names() -> &'static [String] {
    &TOOL_NAMES
}

pub(crate) fn operations() -> impl Iterator<Item = (&'static str, Method, &'static str, &'static Value)> {
    let paths = CONTRACT["paths"].as_object().expect("paths");
    tool_names().iter().map(|name| {
        paths
            .iter()
            .find_map(|(path, item)| {
                ["get", "post", "put", "patch", "delete"]
                    .into_iter()
                    .find(|method| item[*method]["operationId"] == name.as_str())
                    .map(|method| {
                        let parsed = method.to_uppercase().parse().expect("an HTTP method");
                        (name.as_str(), parsed, path.as_str(), &item[method])
                    })
            })
            .unwrap_or_else(|| panic!("mcp-tools.json: {name} is not an operation of openapi.json"))
    })
}

pub(crate) fn is_read_only(method: &Method, read_only: bool) -> bool {
    *method == Method::GET || read_only
}

pub(crate) fn ask_definition() -> Value {
    serde_json::from_str(include_str!("mcp-ask.json")).expect("mcp-ask.json")
}

/// The built-in server's read-only tools from Gateway and the local ask tool.
pub fn read_only_tool_names() -> impl Iterator<Item = &'static str> {
    operations()
        .filter_map(|(name, method, _, op)| is_read_only(&method, op["x-nexus-read-only"] == true).then_some(name))
        .chain((ask_definition()["annotations"]["readOnlyHint"] == true).then_some(ASK_TOOL_NAME))
}
