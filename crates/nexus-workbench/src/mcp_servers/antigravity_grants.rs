use serde_json::Value;

use super::{BROWSER, BUILTIN, nexus_tools_safe_without_approval};
use crate::{browser_routing, linked::SubsessionAgents, orchestra};

/// Built-in MCP servers with Antigravity tool grants.
pub const ANTIGRAVITY_GRANT_SERVERS: [&str; 3] = [BUILTIN, orchestra::SERVER, BROWSER];

/// These grants skip Antigravity's check in Auto and Default, as the live probe confirmed.
/// Grant only read-only tools. Terminal tools are excluded on purpose.
/// Confirm a tool has no side effects before adding its name to the expected set.
pub fn antigravity_allow_rules() -> Vec<String> {
    let mut rules: Vec<_> = nexus_read_only_tools(false)
        .into_iter()
        .map(|(server, name)| format!("mcp({server}/{name})"))
        .collect();
    rules.sort_unstable();
    rules.dedup();
    rules
}

pub(crate) fn nexus_read_only_tools(terminal: bool) -> Vec<(&'static str, String)> {
    let built_in = nexus_tools_safe_without_approval()
        .into_iter()
        .map(|name| (BUILTIN, name));
    let app = orchestra::tools::list(SubsessionAgents::all())
        .into_iter()
        .chain(orchestra::actions::definitions())
        .chain(
            terminal
                .then(|| crate::terminal::definitions(false))
                .into_iter()
                .flatten(),
        );
    built_in
        .chain(read_only_tools(orchestra::SERVER, app))
        .chain(read_only_tools(
            BROWSER,
            browser_routing::tool_definitions().into_iter(),
        ))
        .collect()
}

fn read_only_tools(
    server: &'static str,
    tools: impl Iterator<Item = Value>,
) -> impl Iterator<Item = (&'static str, String)> {
    tools
        .filter(|tool| tool["annotations"]["readOnlyHint"] == true)
        .map(move |tool| (server, tool["name"].as_str().expect("built-in tool name").to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antigravity_grants_match_the_reviewed_read_only_set() {
        let expected = [
            "mcp(nexus/checkPage)",
            "mcp(nexus/connectors)",
            "mcp(nexus/currentTenant)",
            "mcp(nexus/describeConnector)",
            "mcp(nexus/getAgentAdoption)",
            "mcp(nexus/getAgentPolicy)",
            "mcp(nexus/getAgentSession)",
            "mcp(nexus/getBilling)",
            "mcp(nexus/getBillingStatement)",
            "mcp(nexus/getChatUsage)",
            "mcp(nexus/getDesignSystem)",
            "mcp(nexus/getOrgSettings)",
            "mcp(nexus/getOrganizationPolicy)",
            "mcp(nexus/getPage)",
            "mcp(nexus/getPageSource)",
            "mcp(nexus/getPersonBudget)",
            "mcp(nexus/getProviderKey)",
            "mcp(nexus/getSpendCall)",
            "mcp(nexus/getTeam)",
            "mcp(nexus/getTeamBudget)",
            "mcp(nexus/getTeamPolicy)",
            "mcp(nexus/githubApp)",
            "mcp(nexus/listAgentSessions)",
            "mcp(nexus/listAuditEvents)",
            "mcp(nexus/listBillingStatements)",
            "mcp(nexus/listBudgets)",
            "mcp(nexus/listDesignSystems)",
            "mcp(nexus/listMembers)",
            "mcp(nexus/listModels)",
            "mcp(nexus/listNotifications)",
            "mcp(nexus/listOperatorControls)",
            "mcp(nexus/listOrgDomains)",
            "mcp(nexus/listOrgs)",
            "mcp(nexus/listPageComments)",
            "mcp(nexus/listPageTrash)",
            "mcp(nexus/listPages)",
            "mcp(nexus/listPendingTeamMembers)",
            "mcp(nexus/listProviderKeys)",
            "mcp(nexus/listRepositories)",
            "mcp(nexus/listSpendCalls)",
            "mcp(nexus/listTeams)",
            "mcp(nexus/listTokens)",
            "mcp(nexus/listWriteGrants)",
            "mcp(nexus/modules)",
            "mcp(nexus/readConnector)",
            "mcp(nexus/read_nexus_docs)",
            "mcp(nexus/recall)",
            "mcp(nexus/search_nexus_docs)",
            "mcp(nexus/spend)",
            "mcp(nexus/usage)",
            "mcp(nexus_app/check_usage)",
            "mcp(nexus_app/find_app_action)",
            "mcp(nexus_app/inbox_status)",
            "mcp(nexus_app/list_projects)",
            "mcp(nexus_app/list_schedules)",
            "mcp(nexus_app/list_sessions)",
            "mcp(nexus_app/message_status)",
            "mcp(nexus_app/whoami)",
            "mcp(nexus_browser/browser_console)",
            "mcp(nexus_browser/browser_read)",
            "mcp(nexus_browser/browser_tabs)",
        ];

        assert_eq!(antigravity_allow_rules(), expected);
    }
}
