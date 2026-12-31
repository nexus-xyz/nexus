use super::levels::{NEXUS_READS, NEXUS_WORK, level};
use super::*;
use crate::orchestra::{AppActions, Toolsets};

const MODES: [PermissionMode; 5] = [
    PermissionMode::Plan,
    PermissionMode::Default,
    PermissionMode::AcceptEdits,
    PermissionMode::Auto,
    PermissionMode::BypassPermissions,
];

#[test]
fn each_mode_runs_asks_or_refuses_each_level() {
    use Level::*;
    let refuse = || Gate::Refuse("refused".into());
    let (run, ask) = (|| Gate::Run, || Gate::Ask);
    let table = [
        (PermissionMode::Plan, [run(), refuse(), refuse(), refuse()]),
        (PermissionMode::Default, [run(), ask(), ask(), ask()]),
        (PermissionMode::AcceptEdits, [run(), ask(), ask(), ask()]),
        (PermissionMode::Auto, [run(), run(), ask(), ask()]),
        (PermissionMode::BypassPermissions, [run(), run(), run(), ask()]),
    ];
    for (mode, expected) in table {
        for (level, expected) in [Look, Work, Reach, PersonOnly].into_iter().zip(expected) {
            let got = match gate(mode, level) {
                Gate::Refuse(_) => refuse(),
                other => other,
            };
            assert_eq!(got, expected, "{mode:?} {level:?}");
        }
    }
}

/// Every tool `nexus_app` can list, with every toolset on.
fn app_tools() -> Vec<String> {
    let all = Toolsets {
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
    crate::orchestra::definitions(all, true, crate::linked::SubsessionAgents::all())
        .iter()
        .filter_map(|tool| tool["name"].as_str().map(String::from))
        .collect()
}

#[test]
fn every_tool_of_nexus_servers_has_a_level() {
    let app = app_tools();
    assert!(app.len() > 40, "{app:?}");
    for tool in app {
        assert!(level(Server::App, &tool).is_some(), "nexus_app {tool}");
    }
    let builtin = nexus_client::mcp_catalog::tool_names()
        .iter()
        .cloned()
        .chain(
            crate::app_tools::pull_watch_tool_definitions()
                .into_iter()
                .filter_map(|t| t["name"].as_str().map(String::from)),
        )
        .chain([crate::app_tools::SECRET_TOOL_NAME, crate::app_tools::RELEASE_TOOL_NAME].map(String::from))
        .chain(nexus_client::mcp_catalog::DOCS_TOOL_NAMES.map(String::from))
        .chain([nexus_client::mcp_catalog::ASK_TOOL_NAME.to_owned()])
        .chain(
            nexus_agent_memory::tools::definitions()
                .into_iter()
                .filter_map(|t| t["name"].as_str().map(String::from)),
        );
    for tool in builtin {
        assert!(level(Server::Nexus, &tool).is_some(), "nexus {tool}");
    }
    let browser = crate::browser_routing::tool_definitions()
        .iter()
        .filter_map(|tool| tool["name"].as_str().map(String::from))
        .chain([crate::browser_routing::BYPASS_TOOL.to_owned()])
        .collect::<Vec<_>>();
    assert!(browser.len() > 5);
    for tool in browser {
        assert!(level(Server::Browser, &tool).is_some(), "nexus_browser {tool}");
    }
    assert_eq!(level(Server::App, "no_such_tool"), None);
}

/// The built-in server's reads and named writes are the contract's: a renamed operation fails here.
#[test]
fn the_built_in_servers_named_tools_are_in_its_contract() {
    let names = nexus_client::mcp_catalog::tool_names();
    for tool in NEXUS_READS.iter().chain(&NEXUS_WORK) {
        assert!(names.iter().any(|name| name == tool), "{tool}");
    }
    assert_eq!(level(Server::Nexus, "writeConnector"), Some(Level::Reach));
}

/// A contract tool is Look exactly when it only reads.
#[cfg(any(feature = "opencode", feature = "memory-mcp", feature = "vibe"))]
#[test]
fn a_contract_tool_is_look_when_it_only_reads() {
    for tool in nexus_client::mcp::tools() {
        let look = level(Server::Nexus, &tool.name) == Some(Level::Look);
        assert_eq!(look, tool.is_read_only(), "{}", tool.name);
    }
}

#[test]
fn tools_with_their_own_gate_run_at_the_dispatch_in_every_mode() {
    let own = [
        (Server::App, "terminal_run"),
        (Server::App, "terminal_request_user"),
        (Server::App, crate::orchestra::actions::DO),
        (Server::App, crate::orchestra::tools::START),
        (Server::App, crate::orchestra::tools::REQUEST_ENABLE),
        (Server::App, crate::orchestra::bot_memory::MEMORY_SAVE),
        (Server::App, crate::orchestra::bot_setup::PROPOSE),
        (Server::Nexus, crate::app_tools::SECRET_TOOL_NAME),
        (Server::Browser, "browser_click"),
    ];
    for mode in MODES {
        for (server, tool) in own {
            assert_eq!(dispatch_gate(mode, server, tool), Gate::Run, "{mode:?} {tool}");
        }
    }
    assert_eq!(
        dispatch_gate(PermissionMode::Auto, Server::App, crate::orchestra::bots::CREATE_BOT),
        Gate::Ask
    );
    assert_eq!(
        dispatch_gate(
            PermissionMode::BypassPermissions,
            Server::App,
            crate::orchestra::bots::CREATE_BOT
        ),
        Gate::Run
    );
    assert_eq!(
        dispatch_gate(PermissionMode::Default, Server::App, "no_such_tool"),
        Gate::Run
    );
}

#[test]
fn an_ask_names_a_nexus_tool_by_its_server() {
    assert_eq!(
        nexus_tool("mcp__nexus_app__create_bot"),
        Some((Server::App, "create_bot"))
    );
    assert_eq!(
        nexus_tool("mcp__nexus__writeConnector"),
        Some((Server::Nexus, "writeConnector"))
    );
    assert_eq!(
        nexus_tool("mcp__nexus_browser__browser_open"),
        Some((Server::Browser, "browser_open"))
    );
    for other in [
        "mcp__github__create_issue",
        "Bash",
        "nexus_app__create_bot",
        "mcp__nexus_apps__x",
    ] {
        assert_eq!(nexus_tool(other), None, "{other}");
    }
}
