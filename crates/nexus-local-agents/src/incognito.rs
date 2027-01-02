//! An incognito run: the agent keeps no history, transcript or telemetry of its own, and exports no usage. Each agent's
//! own flags are its [`LocalAgentT::incognito`](crate::agents::LocalAgentT::incognito). An agent that cannot keep
//! nothing on a route says no, and the caller starts no incognito run on it.

use std::collections::HashMap;
use std::path::Path;

use nexus_agents::Agent;

use crate::agents::local;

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

/// Whether variable `name` sends an agent's usage or telemetry somewhere: Claude Code's switch, and every
/// OpenTelemetry one (`OTEL_*`), Gateway's usage sink and the person's own exporters alike. In any case: Windows
/// ignores it.
pub(crate) fn telemetry(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    name == "CLAUDE_CODE_ENABLE_TELEMETRY" || name.starts_with("OTEL_")
}

/// Removes every variable that would export usage or telemetry. The run gets no other: its environment is cleared.
pub(crate) fn without_telemetry(env: &mut HashMap<String, String>) {
    env.retain(|name, _| !telemetry(name));
}

/// Removes each `-c <key>...` override whose key starts with `prefix`, before a `--` that ends the agent's options.
pub(crate) fn without_overrides(args: &mut Vec<String>, prefix: &str) {
    let end = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
    let mut at = 0;
    let mut kept = Vec::with_capacity(args.len());
    while at < args.len() {
        if at + 1 < end && args[at] == "-c" && args[at + 1].starts_with(prefix) {
            at += 2;
            continue;
        }
        kept.push(std::mem::take(&mut args[at]));
        at += 1;
    }
    *args = kept;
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
