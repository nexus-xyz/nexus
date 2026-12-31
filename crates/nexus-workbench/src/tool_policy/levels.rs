//! The [`Level`] of each tool of Nexus's own servers. A test fails for each tool a server lists that has no level
//! here. A contract write of the built-in server that is not named is [`Level::Reach`].

use super::{Level, Server};
use crate::app_tools::{PULL_WATCH_TOOL_NAMES, RELEASE_TOOL_NAME, SECRET_TOOL_NAME};
use crate::orchestra::{actions, bot_memory, bot_setup, bots, get_repository, keep_awake, tools, whoami};

/// The level of `tool` of `server`. None: the server has no such tool.
pub fn level(server: Server, tool: &str) -> Option<Level> {
    match server {
        Server::App => app(tool),
        Server::Nexus => nexus(tool),
        Server::Browser => browser(tool),
    }
}

/// `nexus_app`'s tools ([`crate::orchestra::definitions`]).
fn app(tool: &str) -> Option<Level> {
    use Level::*;
    let level = match tool {
        tools::WAIT
        | tools::READ_SESSION_RESULT
        | tools::LIST
        | tools::LIST_PROJECTS
        | tools::SUBSCRIBE
        | tools::MESSAGE_STATUS
        | tools::INBOX_STATUS
        | tools::INBOX_READ
        | tools::SCHEDULES
        | tools::CHECK_USAGE
        | whoami::NAME
        // A report goes to the session's own parent, which asked for it.
        | tools::REPORT
        | "terminal_read"
        | "terminal_list"
        | actions::FIND
        | bots::LIST_BOTS
        | bots::GET_BOTS_POLICY
        | bot_memory::MEMORY_SEARCH
        | bot_memory::MEMORY_GET
        | bot_setup::READ
        | bot_setup::PREVIEW
        | "recall" => Look,
        // `start_session` in another project is Reach: its card decides that ([`crate::session_choice`]).
        tools::START
        | tools::MESSAGE
        | tools::EDIT_MESSAGE
        | tools::INBOX_SEND
        | tools::INBOX_EDIT
        | tools::STOP
        // A draft: it is off until the person turns it on.
        | tools::SCHEDULE
        | "terminal_open"
        | "terminal_run"
        | "terminal_input"
        | "terminal_interrupt"
        | "terminal_stop"
        | bots::MESSAGE_BOT
        | bot_memory::MEMORY_SAVE
        | bot_memory::MEMORY_UPDATE
        | bot_memory::MEMORY_FORGET
        // A proposal: the person approves it in Nexus.
        | bot_setup::PROPOSE
        | bot_setup::PROPOSE_BOT
        | get_repository::NAME
        | keep_awake::NAME
        | "remember"
        | "edit"
        | "forget" => Work,
        tools::HANDOFF
        | tools::ARCHIVE
        | tools::UNSCHEDULE
        | bots::CREATE_BOT
        | bots::SET_BOTS_POLICY
        // A worker is a session of its own, on cloud time.
        | bots::START_WORKER => Reach,
        tools::REQUEST_ENABLE | "terminal_request_user" | actions::DO => PersonOnly,
        _ => return None,
    };
    Some(level)
}

/// The built-in `nexus` server's own writes that stay in the person's reach: a private page, a notification.
pub(super) const NEXUS_WORK: [&str; 5] = [
    "createPage",
    "writePageVersion",
    "changePageTrash",
    "doneNotification",
    "testPolicy",
];

/// The built-in server's contract tools that only read (a `GET`, or a `POST` marked `x-nexus-read-only`). A test
/// checks this list against the contract.
pub(super) const NEXUS_READS: [&str; 47] = [
    "currentTenant",
    "spend",
    "listBudgets",
    "getPersonBudget",
    "getTeamBudget",
    "usage",
    "getAgentAdoption",
    "getChatUsage",
    "listModels",
    "listTeams",
    "getTeam",
    "listAgentSessions",
    "getAgentSession",
    "modules",
    "listNotifications",
    "listOrgs",
    "getOrgSettings",
    "listOrgDomains",
    "listMembers",
    "listAuditEvents",
    "getBilling",
    "listBillingStatements",
    "getBillingStatement",
    "listProviderKeys",
    "getProviderKey",
    "listPendingTeamMembers",
    "getOrganizationPolicy",
    "getTeamPolicy",
    "getAgentPolicy",
    "listOperatorControls",
    "listWriteGrants",
    "listSpendCalls",
    "getSpendCall",
    "listTokens",
    "connectors",
    "describeConnector",
    "readConnector",
    "listRepositories",
    "githubApp",
    "listPages",
    "listPageTrash",
    "getPage",
    "getPageSource",
    "listPageComments",
    "listDesignSystems",
    "getDesignSystem",
    "checkPage",
];

/// The built-in `nexus` server's tools: the contract's ([`nexus_client::mcp_catalog`]), and the ones the app or the
/// server answers itself. A contract write not named here, such as `writeConnector` or an organization's setting, is
/// Reach.
fn nexus(tool: &str) -> Option<Level> {
    use Level::*;
    use nexus_client::mcp_catalog::{ASK_TOOL_NAME, DOCS_TOOL_NAMES, tool_names};
    let level = match tool {
        SECRET_TOOL_NAME => PersonOnly,
        RELEASE_TOOL_NAME | "list_pull_requests" | "recall" => Look,
        tool if DOCS_TOOL_NAMES.contains(&tool) || NEXUS_READS.contains(&tool) => Look,
        // `ask` spends model budget.
        ASK_TOOL_NAME | "remember" | "edit" | "forget" => Work,
        tool if PULL_WATCH_TOOL_NAMES.contains(&tool) || NEXUS_WORK.contains(&tool) => Work,
        tool if tool_names().iter().any(|name| name == tool) => Reach,
        _ => return None,
    };
    Some(level)
}

/// `nexus_browser`'s tools ([`crate::browser_routing::tool_definitions`]). The browser gates them itself.
fn browser(tool: &str) -> Option<Level> {
    use Level::*;
    let level = match tool {
        "browser_read" | "browser_screenshot" | "browser_tabs" | "browser_console" => Look,
        "browser_open" | "browser_new_tab" | "browser_back" | "browser_forward" | "browser_reload"
        | "browser_click" | "browser_type" => Work,
        crate::browser_routing::BYPASS_TOOL => Reach,
        _ => return None,
    };
    Some(level)
}
