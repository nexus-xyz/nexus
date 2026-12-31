use std::collections::BTreeSet;

use super::*;
use crate::orchestra::{AppActions, Toolsets};

fn names(tools: impl IntoIterator<Item = serde_json::Value>) -> BTreeSet<String> {
    tools
        .into_iter()
        .map(|tool| tool["name"].as_str().expect("tool name").to_owned())
        .collect()
}

/// The app server lists, with every toolset on, exactly the tools of [`app`].
#[test]
fn the_app_list_is_every_tool_the_app_server_lists() {
    let every = Toolsets {
        crew: true,
        report: true,
        browser: true,
        terminal: true,
        memory: true,
        app: AppActions::Full,
        bots: true,
        awake: true,
        repositories: true,
        bot_memory: true,
        bot_setup: true,
    };
    let listed = names(orchestra::definitions(
        every,
        false,
        crate::linked::SubsessionAgents::all(),
    ));
    assert_eq!(app().into_iter().collect::<BTreeSet<_>>(), listed);
}

/// The built-in server lists the contract's tools, `ask`, the docs tools and the memory tools, and the app's socket
/// adds the pull request and secret tools. [`builtin`] names each of them.
#[cfg(any(feature = "opencode", feature = "memory-mcp", feature = "vibe"))]
#[test]
fn the_builtin_list_is_every_tool_the_builtin_server_lists() {
    let listed = nexus_client::mcp::tools()
        .into_iter()
        .map(|tool| tool.name)
        .chain(names([nexus_client::mcp_ask::listed()]))
        .chain(names(nexus_client::mcp_docs::listed()))
        .chain(names(nexus_agent_memory::tools::definitions()))
        .chain(names(crate::app_tools::pull_watch_tool_definitions()))
        .chain(names([
            crate::app_tools::secret_tool_definition(),
            crate::app_tools::release_tool_definition(),
        ]))
        .collect::<BTreeSet<_>>();
    assert_eq!(builtin().into_iter().collect::<BTreeSet<_>>(), listed);
}
