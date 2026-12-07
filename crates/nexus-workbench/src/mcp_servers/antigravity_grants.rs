use serde_json::Value;

use super::{BROWSER, BUILTIN, nexus_tools_safe_without_approval};
use crate::{browser_routing, linked::SubsessionAgents, orchestra};

/// Antigravity grants for read-only tools from the built-in Nexus servers.
pub fn antigravity_allow_rules() -> Vec<String> {
    let mut rules: Vec<_> = nexus_tools_safe_without_approval()
        .into_iter()
        .map(|name| format!("mcp({BUILTIN}/{name})"))
        .collect();
    let app_tools = orchestra::tools::list(SubsessionAgents::all())
        .into_iter()
        .filter(is_read_only);
    rules.extend(tool_rules(orchestra::SERVER, app_tools));
    let browser_tools = browser_routing::tool_definitions().into_iter().filter(is_read_only);
    rules.extend(tool_rules(BROWSER, browser_tools));
    rules.sort_unstable();
    rules.dedup();
    rules
}

fn is_read_only(tool: &Value) -> bool {
    tool["annotations"]["readOnlyHint"] == true
}

fn tool_rules(server: &str, tools: impl Iterator<Item = Value>) -> impl Iterator<Item = String> {
    tools.map(move |tool| {
        let name = tool["name"].as_str().expect("built-in tool name");
        format!("mcp({server}/{name})")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antigravity_grants_cover_app_reads_and_exclude_terminal_tools() {
        let rules = antigravity_allow_rules();
        let tools: Vec<_> = rules
            .iter()
            .filter_map(|rule| rule.strip_prefix("mcp(nexus_app/")?.strip_suffix(')'))
            .collect();

        assert_eq!(tools, ["list_projects", "list_schedules", "list_sessions"]);
        assert!(!tools.iter().any(|name| name.starts_with("terminal_")));
    }

    #[test]
    fn antigravity_grants_cover_browser_reads_but_leave_actions_to_the_agent() {
        let rules = antigravity_allow_rules();
        let tools: Vec<_> = rules
            .iter()
            .filter_map(|rule| rule.strip_prefix("mcp(nexus_browser/")?.strip_suffix(')'))
            .collect();

        assert_eq!(
            tools,
            ["browser_console", "browser_read", "browser_screenshot", "browser_tabs"]
        );
        assert!(rules.iter().any(|rule| rule == "mcp(nexus/recall)"));
        assert!(!rules.iter().any(|rule| rule == "mcp(nexus/ask)"));
    }
}
