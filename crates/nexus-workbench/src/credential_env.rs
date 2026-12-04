//! The variables a stdio MCP server never gets from Claude Code when it starts through Nexus's launcher
//! ([`crate::mcp_launch`]). Claude Code starts its stdio servers with its whole environment, and Nexus puts the
//! person's Nexus token and the run's credentials there. The list holds Nexus's own credential names and the names
//! Nexus sets, or removes, for Claude Code, so the person's own variables still reach their servers. That includes
//! what a host adds from the person's own files, such as nexus-host's `agent.env` (`GH_TOKEN`). A server's own declared
//! values are added after the removal, so a server still gets a value it declares under one of these names.

use nexus_agents::{AgentT, Claude};
use nexus_credentials::{
    ANTHROPIC_AUTH_ENV, NEXUS_API_KEY_ENV, OTEL_LOGS_HEADERS_ENV, loopback_grant, machine_key, plan_sign_in,
};

/// Nexus's own run variables, by prefix: the app socket's address and credential, the built-in server's Gateway and
/// token, the remote servers' header values (`mcp_servers`), and the browser server's socket and credential.
const NEXUS_PREFIXES: [&str; 2] = ["NEXUS_MCP_", "NEXUS_BROWSER_"];

const NAMES: &[&str] = &[
    // The key Claude Code uses for its model calls through Gateway.
    ANTHROPIC_AUTH_ENV,
    // The key Codex and Nexus's own agent use for model calls.
    NEXUS_API_KEY_ENV,
    // The bearer for plan usage reports.
    OTEL_LOGS_HEADERS_ENV,
    // The key OpenCode uses for its model calls.
    machine_key::OPENCODE_KEY_ENV,
    // The person's Claude plan sign-in.
    plan_sign_in::ANTHROPIC_TOKEN_ENV,
    // The bearer for the orchestration server.
    loopback_grant::ORCHESTRA_ENV,
    // The token Claude Code sets for its messaging socket.
    "CLAUDE_CODE_MESSAGING_TOKEN",
];

fn exact_names() -> impl Iterator<Item = &'static str> {
    // These settings could send Claude Code past Gateway.
    Claude.entry().billing.plan_overrides.iter().chain(NAMES).copied()
}

/// Whether a server started through the launcher for Claude Code loses the variable `name`. Windows compares names
/// without case, as its environment does.
pub fn stripped(name: &str) -> bool {
    let same = |listed: &str| {
        if cfg!(windows) {
            listed.eq_ignore_ascii_case(name)
        } else {
            listed == name
        }
    };
    // The prefixes are upper case.
    let prefixed = |prefix: &str| {
        if cfg!(windows) {
            name.to_ascii_uppercase().starts_with(prefix)
        } else {
            name.starts_with(prefix)
        }
    };
    exact_names().any(same) || NEXUS_PREFIXES.iter().any(|prefix| prefixed(prefix))
}

#[cfg(test)]
#[path = "credential_env_tests.rs"]
mod tests;
