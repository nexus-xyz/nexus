use std::{
    borrow::Cow,
    collections::{BTreeSet, HashMap},
};

use serde_json::{Map, Value, json};

use crate::{
    acp::McpTool,
    mcp_servers::{self, BROWSER, BUILTIN, SessionMcp},
    orchestra,
};

const NEXUS_SERVERS: [&str; 4] = [BUILTIN, BROWSER, crate::video_routing::NAME, orchestra::SERVER];

pub(super) fn reserved_namespace(name: &str) -> bool {
    !NEXUS_SERVERS.contains(&name) && NEXUS_SERVERS.contains(&configured_server_name(name).replace('-', "_").as_str())
}

fn configured_server_name(name: &str) -> &str {
    name.trim_matches(['-', '_'])
}

const SHELL_TOOLS: [&str; 4] = ["bash", "bash_*", "git_bash*", "powershell*"];

pub(super) fn tool_name<'a>(update: &'a Value, servers: &[String]) -> Option<McpTool<'a>> {
    [update.pointer("/_meta/tool_name"), update.get("title")]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|name| name.strip_prefix("mcp_")?.split_once('.'))
        .find(|(server, tool)| {
            [*server, *tool].into_iter().all(crate::acp::mcp_name_segment)
                && !server.ends_with('_')
                && !tool.starts_with('_')
                && servers.iter().any(|name| name == server)
        })
        .map(|(server, tool)| McpTool {
            name: format!("mcp__{server}__{tool}"),
            input: update.get("rawInput").map(Cow::Borrowed),
        })
}

pub(super) fn terminal(mcp: &SessionMcp) -> bool {
    mcp.app_servers.session_tools.is_some_and(|tools| tools.terminal)
}

fn take_values(env: &mut HashMap<String, String>, name: &str) -> Vec<String> {
    let mut keys: Vec<_> = env
        .keys()
        .filter(|key| key.eq_ignore_ascii_case(name))
        .cloned()
        .collect();
    keys.sort_unstable();
    keys.into_iter().filter_map(|key| env.remove(&key)).collect()
}

fn set(env: &mut HashMap<String, String>, name: &str, value: &str) {
    take_values(env, name);
    env.insert(name.into(), value.into());
}

fn merge_tool(tools: &mut Map<String, Value>, tool: &str, fields: Map<String, Value>) {
    let config = tools.entry(tool.to_owned()).or_insert_with(|| json!({}));
    let Some(config) = config.as_object_mut() else { return };
    for (name, value) in fields {
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "allowlist" => {}
            "permission" => {
                if matches!(value.as_str(), Some("ask" | "never")) && config.get("permission") != Some(&json!("never"))
                {
                    config.insert(name, value);
                }
            }
            _ => {
                config.insert(name, value);
            }
        }
    }
}

fn inherited_tools(env: &mut HashMap<String, String>) -> Map<String, Value> {
    let mut tools = Map::new();
    for value in take_values(env, "VIBE_TOOLS") {
        if let Ok(entries) = serde_json::from_str::<Map<String, Value>>(&value) {
            for (tool, config) in entries {
                if let Value::Object(config) = config {
                    merge_tool(&mut tools, &tool, config);
                }
            }
        }
    }
    env.retain(|name, value| {
        let name = name.to_ascii_lowercase();
        let Some(suffix) = name.strip_prefix("vibe_tools__") else {
            return true;
        };
        match suffix.split_once("__") {
            None => {
                if let Ok(config) = serde_json::from_str(value) {
                    merge_tool(&mut tools, suffix, config);
                }
            }
            Some((tool, "permission")) => {
                merge_tool(&mut tools, tool, Map::from_iter([("permission".into(), json!(value))]))
            }
            Some((_, field)) if field == "allowlist" || field.starts_with("allowlist__") => {}
            Some(_) => return true,
        }
        false
    });
    tools
}

pub(super) fn configure(env: &mut HashMap<String, String>, mcp: &SessionMcp) {
    // Make Smart Approve available. Confirm the requested mode before the first prompt.
    set(env, "VIBE_DEFAULT_APPROVAL_POLICY", super::SMART_APPROVE);
    set(env, "VIBE_BYPASS_TOOL_PERMISSIONS", "false");
    if terminal(mcp) {
        let mut disabled: BTreeSet<String> = take_values(env, "VIBE_DISABLED_TOOLS")
            .into_iter()
            .filter_map(|value| serde_json::from_str::<Vec<String>>(&value).ok())
            .flatten()
            .collect();
        disabled.extend(SHELL_TOOLS.map(str::to_owned));
        env.insert("VIBE_DISABLED_TOOLS".into(), json!(disabled).to_string());
    }
    let delivered = |server| match server {
        BUILTIN => mcp.has_builtin_nexus(),
        BROWSER => mcp.app_servers.browser && mcp.servers.iter().any(|entry| entry["name"] == BROWSER),
        orchestra::SERVER => mcp.app_servers.session_tools.is_some(),
        _ => false,
    };
    let mut tools = inherited_tools(env);
    for (server, tool) in mcp_servers::antigravity_grants::nexus_read_only_tools(terminal(mcp)) {
        if delivered(server) {
            let key = format!("{server}_{tool}");
            if mcp
                .servers
                .iter()
                .filter_map(|entry| entry["name"].as_str())
                .any(|name| {
                    !NEXUS_SERVERS.contains(&name)
                        && key
                            .strip_prefix(configured_server_name(name))
                            .is_some_and(|suffix| suffix.starts_with('_'))
                })
            {
                continue;
            }
            let permission = tools
                .iter()
                .filter(|(name, _)| name.eq_ignore_ascii_case(&key))
                .filter_map(|(_, value)| value["permission"].as_str())
                .max()
                .unwrap_or("always")
                .to_owned();
            tools.entry(key).or_insert_with(|| json!({}))["permission"] = json!(permission);
        }
    }
    if !tools.is_empty() {
        env.insert("VIBE_TOOLS".into(), json!(tools).to_string());
    }
}
