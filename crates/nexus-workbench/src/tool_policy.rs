//! One permission policy for Nexus's own tools: the `nexus_app`, `nexus` and `nexus_browser` MCP servers.
//!
//! Each tool has a [`Level`] ([`levels`]). The session's mode in force at call time and the level give the [`Gate`]:
//! the tool runs, Nexus asks the person ([`ask`]), or the tool is refused. The dispatch of each server that the engine
//! serves enforces it: `nexus_app` in `orchestra::http`, and the built-in `nexus` server through the app's socket
//! (`mcp_bridge::route`). So when an agent asks about one of these tools, the workbench allows the agent's ask once and
//! leaves the decision to this gate ([`answered_by_nexus`]).
//!
//! A tool with its own mode-aware gate keeps it, and runs here ([`own_gate`]): the terminal tools, the app actions,
//! `start_session`, `request_schedule_enable`, `request_secret` and the browser's tools. A bot's own memory and setup
//! tools run here too: only a bot's run has them, and Gateway serves them for that bot alone.

use crate::event::{PermissionMode, SessionAgent};
use crate::mcp_servers::{BROWSER, BUILTIN};

pub mod ask;
#[cfg(test)]
pub(crate) mod ask_tests;
pub mod levels;
#[cfg(test)]
mod tests;

/// How far a tool reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Reads, lists, status and screenshots. It changes nothing.
    Look,
    /// Work inside the session's own reach: its terminal, its subsessions in its own project, a draft schedule, a
    /// private page, a message.
    Work,
    /// Work that outlasts the session or reaches past it: a bot, a connector write, another project, an
    /// organization's settings.
    Reach,
    /// Only the person can do it: a secret, turning a schedule on, an app action that asks to confirm.
    PersonOnly,
}

/// What a call of a tool does in a mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    Run,
    /// Nexus asks the person, and the tool runs only when they allow it.
    Ask,
    /// The tool does not run. The text says why.
    Refuse(String),
}

/// One of Nexus's own MCP servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Server {
    /// `nexus_app` ([`crate::orchestra::SERVER`]).
    App,
    /// The built-in `nexus` server ([`BUILTIN`]).
    Nexus,
    /// `nexus_browser` ([`BROWSER`]).
    Browser,
}

impl Server {
    pub fn parse(name: &str) -> Option<Server> {
        match name {
            crate::orchestra::SERVER => Some(Server::App),
            BUILTIN => Some(Server::Nexus),
            BROWSER => Some(Server::Browser),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Server::App => crate::orchestra::SERVER,
            Server::Nexus => BUILTIN,
            Server::Browser => BROWSER,
        }
    }
}

/// What a call at `level` does in `mode`.
///
/// | mode | Look | Work | Reach | PersonOnly |
/// | Plan | Run | Refuse | Refuse | Refuse |
/// | Default | Run | Ask | Ask | Ask |
/// | AcceptEdits | Run | Ask | Ask | Ask |
/// | Auto | Run | Run | Ask | Ask |
/// | BypassPermissions | Run | Run | Run | Ask |
pub fn gate(mode: PermissionMode, level: Level) -> Gate {
    use Level::*;
    use PermissionMode::*;
    match (mode, level) {
        (_, Look) => Gate::Run,
        (Plan, _) => Gate::Refuse("A session in Plan only can't use a tool that changes something.".into()),
        (Default | AcceptEdits, _) => Gate::Ask,
        (Auto, Work) => Gate::Run,
        (Auto, Reach | PersonOnly) => Gate::Ask,
        (BypassPermissions, Work | Reach) => Gate::Run,
        (BypassPermissions, PersonOnly) => Gate::Ask,
    }
}

/// Whether `tool` of `server` has a mode-aware gate of its own, which stays: the dispatch runs it.
pub fn own_gate(server: Server, tool: &str) -> bool {
    match server {
        Server::App => {
            crate::terminal::NAMES.contains(&tool)
                || tool == crate::orchestra::actions::DO
                || tool == crate::orchestra::tools::START
                || tool == crate::orchestra::tools::REQUEST_ENABLE
                // Only a bot's run has these, and nobody watches it to answer an ask. Gateway serves them for that
                // bot alone: the bot's memory, and changes to its setup that the person can undo or must accept.
                || crate::orchestra::bot_memory::NAMES.contains(&tool)
                || crate::orchestra::bot_setup::NAMES.contains(&tool)
        }
        Server::Nexus => tool == crate::app_tools::SECRET_TOOL_NAME,
        // The browser's gate asks for each site and each purchase (`browser_routing::gate`).
        Server::Browser => true,
    }
}

/// What the dispatch of `server` does with a call of `tool` in `mode`. A name that is no tool of the server's goes on
/// to the server, which refuses it: every tool it lists has a level (a test checks it).
pub fn dispatch_gate(mode: PermissionMode, server: Server, tool: &str) -> Gate {
    if own_gate(server, tool) {
        return Gate::Run;
    }
    levels::level(server, tool).map_or(Gate::Run, |level| gate(mode, level))
}

/// The server and the tool that an agent's ask names, as `mcp__<server>__<tool>`, when the server is Nexus's.
/// Every harness gives an MCP tool this name in its approvals.
pub fn nexus_tool(asked: &str) -> Option<(Server, &str)> {
    let (server, tool) = asked.strip_prefix("mcp__")?.split_once("__")?;
    Some((Server::parse(server)?, tool))
}

/// Whether the workbench allows an agent's ask about `tool` once without the person, because Nexus's own gate decides
/// the call ([`dispatch_gate`]). A question or a plan is no tool of Nexus's, so it never matches.
///
/// The terminal tools that run commands are the exception:
/// - Claude Code's ask about one keeps its own path (`terminal::defer_review`). In Auto, its classifier flagged the
///   command, and that review is the person's.
/// - For any other agent, Auto leaves the ask to the person too: there the terminal runs the command without a prompt.
///   In every other mode the terminal stages or refuses the command itself.
pub fn answered_by_nexus(agent: SessionAgent, mode: PermissionMode, tool: &str) -> bool {
    let Some((server, name)) = nexus_tool(tool) else {
        return false;
    };
    let runs_commands = server == Server::App && crate::terminal::EXECUTION_TOOLS.contains(&name);
    if runs_commands {
        return agent != SessionAgent::Claude && mode != PermissionMode::Auto;
    }
    true
}
