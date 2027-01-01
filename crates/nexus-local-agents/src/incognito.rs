//! An incognito run: the agent keeps no history, transcript or telemetry of its own, and exports no usage. Each agent's
//! own flags are its [`LocalAgentT::incognito`](crate::agents::LocalAgentT::incognito). An agent that cannot keep
//! nothing on a route says no, and the caller starts no incognito run on it.

use std::collections::HashMap;
use std::path::Path;

use nexus_agents::Agent;

use crate::agents::local;
use crate::remove_env_var;

/// One run's arguments and environment, as the launch made them, to change for incognito.
pub struct IncognitoRun<'a> {
    pub args: &'a mut Vec<String>,
    pub env: &'a mut HashMap<String, String>,
    /// A folder of this run's own, for what the agent writes whatever it is told. The caller deletes it when the
    /// session closes.
    pub scratch: &'a Path,
    /// The agent signs in with its own files (`Credential::AgentLogin`), so its data folder must stay where it is.
    pub own_login: bool,
}

/// The end of the refusal of an agent that cannot run incognito, after its name.
pub const CANNOT: &str = "can't run incognito. Use Claude Code, Codex or OpenCode.";

/// Changes `run` so that `agent` keeps nothing. An error: `agent` cannot on this route, `run` is as it was, and the
/// error says why, for the person.
pub fn incognito(agent: Agent, run: IncognitoRun<'_>) -> Result<(), String> {
    local(agent)
        .incognito(run)
        .map_err(|why| format!("{} {why}", agent.entry().identity.name))
}

/// The variables that send an agent's usage and telemetry somewhere: Gateway's usage sink and OpenTelemetry.
const TELEMETRY_ENV: &[&str] = &[
    "CLAUDE_CODE_ENABLE_TELEMETRY",
    "OTEL_LOGS_EXPORTER",
    "OTEL_METRICS_EXPORTER",
    "OTEL_TRACES_EXPORTER",
    "OTEL_EXPORTER_OTLP_ENDPOINT",
    "OTEL_EXPORTER_OTLP_HEADERS",
    "OTEL_EXPORTER_OTLP_PROTOCOL",
    "OTEL_EXPORTER_OTLP_LOGS_PROTOCOL",
    "OTEL_EXPORTER_OTLP_LOGS_ENDPOINT",
    "OTEL_EXPORTER_OTLP_LOGS_HEADERS",
];

/// Removes every variable that would export usage or telemetry.
pub(crate) fn without_telemetry(env: &mut HashMap<String, String>) {
    for name in TELEMETRY_ENV {
        remove_env_var(env, name);
    }
}

/// Adds `flag` once, before a `--` that ends the agent's own options.
pub(crate) fn with_flag(args: &mut Vec<String>, flag: &str) {
    if args.iter().take_while(|arg| *arg != "--").any(|arg| arg == flag) {
        return;
    }
    let at = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
    args.insert(at, flag.into());
}

#[cfg(test)]
#[path = "incognito_tests.rs"]
mod tests;
