//! Every tool that Nexus serves to an agent, by server: the built-in `nexus` server, the app's `nexus_app` server and
//! the browser's `nexus_browser` server. Nexus decides each call of these tools by the session's live permission mode,
//! so each agent's launch config pre-allows all of them, and the agent never asks about them as well. Add a new tool
//! to its server's list here, and every agent pre-allows it.

use crate::mcp_servers::{BROWSER, BROWSER_ARG, BUILTIN, McpServer, SERVE_ARG, SessionMcp};
use crate::orchestra;

/// The servers whose tools Nexus decides itself.
pub const SERVERS: [&str; 3] = [BUILTIN, orchestra::SERVER, BROWSER];

/// The built-in `nexus` server's tools: the contract's operations, `ask`, the docs tools, the memory tools, and the
/// pull request and secret tools that the app answers ([`crate::mcp_bridge::route`]).
pub fn builtin() -> Vec<String> {
    use crate::app_tools::{PULL_WATCH_TOOL_NAMES, RELEASE_TOOL_NAME, SECRET_TOOL_NAME};
    use nexus_client::mcp_catalog::{ASK_TOOL_NAME, DOCS_TOOL_NAMES, tool_names};
    let fixed = [ASK_TOOL_NAME]
        .into_iter()
        .chain(DOCS_TOOL_NAMES)
        .chain(nexus_agent_memory::tools::NAMES)
        .chain(PULL_WATCH_TOOL_NAMES)
        .chain([SECRET_TOOL_NAME, RELEASE_TOOL_NAME]);
    tool_names().iter().cloned().chain(fixed.map(String::from)).collect()
}

/// The `nexus_app` server's tools, in every toolset ([`orchestra::Toolsets`]).
pub fn app() -> Vec<String> {
    use orchestra::{actions, bot_memory, bot_setup, bots, get_repository, keep_awake, tools};
    tools::NAMES
        .into_iter()
        .chain([tools::REPORT])
        .chain(crate::terminal::NAMES)
        .chain(actions::NAMES)
        .chain(bots::NAMES)
        .chain(bot_memory::NAMES)
        .chain(bot_setup::NAMES)
        .chain([keep_awake::NAME, get_repository::NAME])
        .chain(nexus_agent_memory::tools::NAMES)
        .map(String::from)
        .collect()
}

/// The `nexus_browser` server's tools.
pub fn browser() -> Vec<String> {
    crate::browser_routing::tool_definitions()
        .iter()
        .filter_map(|tool| tool["name"].as_str().map(String::from))
        .collect()
}

/// Each server of [`SERVERS`] with its tools.
pub fn by_server() -> [(&'static str, Vec<String>); 3] {
    [(BUILTIN, builtin()), (orchestra::SERVER, app()), (BROWSER, browser())]
}

/// The servers of [`SERVERS`] that Nexus added to an ACP session, each with its tools. A server the person configured
/// under one of these names is not among them: Nexus does not decide its calls.
pub fn delivered(mcp: &SessionMcp) -> Vec<(&'static str, Vec<String>)> {
    by_server()
        .into_iter()
        .filter(|(server, _)| {
            let added = match *server {
                BUILTIN => mcp.app_servers.nexus,
                BROWSER => mcp.app_servers.browser,
                _ => mcp.app_servers.session_tools.is_some(),
            };
            added && mcp.servers.iter().any(|entry| entry["name"] == *server)
        })
        .collect()
}

/// The tools of a configured server when it is the built-in or the browser server as the app adds it
/// ([`crate::mcp_servers::builtin`], [`crate::mcp_servers::browser`]). A server the person named so gets none: Nexus
/// does not decide its calls.
pub fn of_server(server: &McpServer) -> Option<Vec<String>> {
    match (server.name.as_str(), server.args.as_slice()) {
        (BUILTIN, [arg]) if arg == SERVE_ARG => Some(builtin()),
        (BROWSER, [arg]) if arg == BROWSER_ARG => Some(browser()),
        _ => None,
    }
}

/// The Nexus tools that Claude Code still asks about: the Terminal tools that start a process or send it input
/// ([`crate::terminal::EXECUTION_TOOLS`]). Outside Auto and Full access, the workbench answers Claude Code's ask once,
/// so the terminal's own card decides. In Auto, Claude Code's own check reviews the command, as it did for its own
/// shell, which the shared terminal replaces.
pub fn claude_asks(server: &str, tool: &str) -> bool {
    server == orchestra::SERVER && crate::terminal::EXECUTION_TOOLS.contains(&tool)
}

#[cfg(test)]
#[path = "nexus_tools_tests.rs"]
mod tests;
