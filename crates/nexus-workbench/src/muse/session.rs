use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::time::Instant;

use super::driver::string;
use super::wire::RpcError;
use crate::acp::StartupInstructions;
use crate::driver;
use crate::harness::ToolNames;
use crate::mcp_servers::{BROWSER, BUILTIN, SessionMcp};
use crate::orchestra::SERVER;

pub(super) const INVENTORY: &str = "mcpServer/readInventory";
const STARTUP_WAIT: Duration = Duration::from_secs(15);
const INVENTORY_INTERVAL: Duration = Duration::from_millis(100);

pub(super) const ADMISSION_REFUSAL: &str =
    "Muse Code did not admit the Nexus tools. Trust the project in Nexus, or update Muse Code and Nexus.";
pub(super) const TOOLS_UNAVAILABLE: &str =
    "Muse Code could not connect to the Nexus tools. Check the session connection and start the session again.";
const COLLISION: &str =
    "Muse Code has a server with a Nexus MCP name. Rename the server in Muse Code and start the session again.";

#[derive(Default)]
pub(super) struct Setup {
    pub(super) trusted: bool,
    pub(super) mcp: SessionMcp,
    pub(super) memory: Option<String>,
    pub(super) discovered: Option<Arc<AtomicBool>>,
    deadline: Option<Instant>,
    retry: Option<Instant>,
    skipped: BTreeSet<String>,
}

impl Setup {
    pub(super) fn begin(&mut self) -> Result<(), String> {
        if self.mcp.app_servers.session_tools.is_none() || self.discovered.is_none() {
            return Err(TOOLS_UNAVAILABLE.into());
        }
        self.deadline = Some(Instant::now() + STARTUP_WAIT);
        Ok(())
    }

    pub(super) fn check_catalog(&mut self, result: &Value) -> Result<(), String> {
        let rows = rows(result)?;
        let settings: BTreeSet<_> = rows.iter().filter_map(|row| string(row, "name")).collect();
        for server in self.mcp.names() {
            if !settings.contains(server.as_str()) {
                continue;
            }
            if server == SERVER
                || server == BUILTIN && self.mcp.app_servers.nexus
                || server == BROWSER && self.mcp.app_servers.browser
            {
                return Err(COLLISION.into());
            }
            self.skipped.insert(server);
        }
        Ok(())
    }

    pub(super) fn set_memory(&mut self, instructions: StartupInstructions) {
        self.memory = match instructions {
            StartupInstructions::Memory(text) => Some(text),
            _ => None,
        };
    }

    pub(super) fn config(&self) -> Value {
        if let Some(discovered) = &self.discovered {
            // Only requests after this process receives its own start or resume count.
            discovered.store(false, Ordering::Release);
        }
        let servers: Map<_, _> = self
            .mcp
            .servers
            .iter()
            .filter_map(|server| {
                let name = string(server, "name")?;
                if self.skipped.contains(name) {
                    return None;
                }
                let entry = if server["type"] == "http" {
                    let mut entry = json!({
                        "transport": "streamableHttp",
                        "url": server["url"],
                        "headers": pairs(&server["headers"]),
                        "mode": "optional",
                    });
                    if name == SERVER {
                        entry["mode"] = json!("required");
                        entry["toolTimeoutSec"] = server["toolTimeoutSec"].clone();
                    }
                    entry
                } else {
                    json!({
                        "transport": "stdio",
                        "command": server["command"],
                        "args": server["args"].as_array().cloned().unwrap_or_default(),
                        "env": pairs(&server["env"]),
                        "mode": "optional",
                    })
                };
                Some((name.to_owned(), entry))
            })
            .collect();
        let mut text =
            driver::session_tool_instructions_for(ToolNames::McpQualified, self.mcp.app_servers.session_tools);
        crate::startup_memory::append(&mut text, self.memory.as_deref());
        let mut config = json!({"mcpServers": servers, "developerPrompt": text});
        if !self.trusted {
            config["admitSessionMcpServers"] = json!(true);
        }
        config
    }

    pub(super) fn check_admission(&self, result: &Value) -> Result<(), String> {
        if self.trusted
            || result["admittedSessionMcpServers"]
                .as_array()
                .is_some_and(|names| names.iter().any(|name| name == SERVER))
        {
            Ok(())
        } else {
            Err(ADMISSION_REFUSAL.into())
        }
    }

    pub(super) fn inventory(&self, result: &Value) -> Result<Value, String> {
        let rows = rows(result)?;
        let mut health: Vec<_> = rows
            .iter()
            .filter_map(|row| {
                let name = string(row, "name")?;
                if self.skipped.contains(name) {
                    return None;
                }
                let status = match string(row, "state") {
                    Some("connected") => "connected",
                    Some("starting") => "starting",
                    Some("failed" | "withheld" | "skipped") => "failed",
                    Some("disconnected" | "forfeited") => "disconnected",
                    Some("disabled") => "disabled",
                    _ => "unavailable",
                };
                Some(json!({"name": name, "status": status}))
            })
            .collect();
        for name in self.mcp.names().into_iter().chain(self.mcp.left_out.iter().cloned()) {
            if !health.iter().any(|row| row["name"] == name) {
                health.push(json!({"name": name, "status": "failed"}));
            }
        }
        Ok(Value::Array(health))
    }

    pub(super) fn ready(&mut self, result: &Value) -> Result<bool, String> {
        let mut nexus = rows(result)?.iter().filter(|row| row["name"] == SERVER);
        let row = nexus
            .next()
            .filter(|_| nexus.next().is_none())
            .ok_or(TOOLS_UNAVAILABLE)?;
        let discovered = self
            .discovered
            .as_ref()
            .is_some_and(|seen| seen.load(Ordering::Acquire));
        let terminal = self.mcp.app_servers.session_tools.is_some_and(|tools| tools.terminal);
        let has_tools = row["tools"].as_array().is_some_and(|tools| {
            tools.iter().filter_map(Value::as_str).any(|tool| {
                if terminal {
                    tool == "terminal_run"
                } else {
                    !tool.is_empty()
                }
            })
        });
        match string(row, "state") {
            Some("connected") if has_tools && discovered => {
                self.deadline = None;
                self.retry = None;
                Ok(true)
            }
            Some("starting") => {
                self.retry = Some(Instant::now() + INVENTORY_INTERVAL);
                Ok(false)
            }
            _ => Err(TOOLS_UNAVAILABLE.into()),
        }
    }

    pub(super) fn wake_at(&self) -> Option<Instant> {
        self.deadline
            .map(|deadline| self.retry.map_or(deadline, |retry| retry.min(deadline)))
    }

    pub(super) fn check_deadline(&self) -> Result<(), String> {
        if self.deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(format!(
                "Muse Code did not verify the Nexus tools within {} seconds. Start the session again.",
                STARTUP_WAIT.as_secs()
            ));
        }
        Ok(())
    }

    pub(super) fn retry_due(&mut self) -> bool {
        self.retry.take().is_some_and(|retry| Instant::now() >= retry)
    }

    pub(super) fn redact<'a>(&self, line: &'a str) -> Cow<'a, str> {
        let token = self
            .mcp
            .servers
            .iter()
            .find(|entry| entry["name"] == SERVER)
            .and_then(|entry| entry["headers"].as_array())
            .and_then(|headers| headers.iter().find(|header| header["name"] == "Authorization"))
            .and_then(|header| string(header, "value"))
            .and_then(|value| value.strip_prefix("Bearer "));
        match token.filter(|token| !token.is_empty() && line.contains(token)) {
            Some(token) => Cow::Owned(line.replace(token, "[redacted]")),
            None => Cow::Borrowed(line),
        }
    }
}

fn pairs(values: &Value) -> Map<String, Value> {
    values
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| Some((string(entry, "name")?.into(), json!(string(entry, "value")?))))
        .collect()
}

fn rows(result: &Value) -> Result<&[Value], String> {
    result["servers"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| TOOLS_UNAVAILABLE.into())
}

pub(super) fn open_failure(error: &RpcError, resume: bool, trusted: bool) -> String {
    let data = error.data.as_ref().unwrap_or(&Value::Null);
    match (string(data, "reason"), string(data, "kind")) {
        (Some("session_mcp_name_conflict"), _) => COLLISION.into(),
        (Some("session_mcp_admission_unserved"), _) | (_, Some("experimentalRequired")) if !trusted => {
            ADMISSION_REFUSAL.into()
        }
        _ => {
            let action = if resume { "resume" } else { "start" };
            format!("Muse Code could not {action} the session. Check its session setup and try again.")
        }
    }
}
