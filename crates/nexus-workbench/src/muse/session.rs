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
use crate::mcp_servers::SessionMcp;
use crate::orchestra::SERVER;

pub(super) const INVENTORY: &str = "mcpServer/readInventory";
const STARTUP_WAIT: Duration = Duration::from_secs(15);
const INVENTORY_INTERVAL: Duration = Duration::from_millis(100);

pub(super) const ADMISSION_REFUSAL: &str =
    "Muse Code did not admit the Nexus tools. Trust the project in Nexus, or update Muse Code and Nexus.";
pub(super) const TOOLS_UNAVAILABLE: &str =
    "Muse Code could not connect to the Nexus tools. Check the session connection and start the session again.";

#[derive(Default)]
pub(super) struct Setup {
    pub(super) mcp: SessionMcp,
    memory: Option<String>,
    pub(super) discovered: Option<Arc<AtomicBool>>,
    deadline: Option<Instant>,
    retry: Option<Instant>,
}

impl Setup {
    pub(super) fn arm_deadline(&mut self) {
        self.deadline = Some(Instant::now() + STARTUP_WAIT);
    }

    pub(super) fn opened(&mut self) {
        self.deadline = None;
    }

    pub(super) fn requires_nexus(&self) -> bool {
        self.mcp.app_servers.session_tools.is_some()
    }

    pub(super) fn set_memory(&mut self, instructions: StartupInstructions) {
        self.memory = match instructions {
            StartupInstructions::Memory(text) => Some(text),
            _ => None,
        };
    }

    pub(super) fn config(&self, trusted: bool) -> Value {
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
                let mut entry = if server["type"] == "http" {
                    json!({
                        "transport": "streamableHttp",
                        "url": server["url"],
                        "headers": pairs(&server["headers"]),
                        "mode": "optional",
                    })
                } else {
                    json!({
                        "transport": "stdio",
                        "command": server["command"],
                        "args": server["args"].as_array().cloned().unwrap_or_default(),
                        "env": pairs(&server["env"]),
                        "mode": "optional",
                    })
                };
                if self.requires_nexus() && name == SERVER {
                    entry["mode"] = json!("required");
                    entry["toolTimeoutSec"] = server["toolTimeoutSec"].clone();
                }
                Some((name.to_owned(), entry))
            })
            .collect();
        let mut text =
            driver::session_tool_instructions_for(ToolNames::McpQualified, self.mcp.app_servers.session_tools);
        crate::startup_memory::append(&mut text, self.memory.as_deref());
        let admit = !trusted && !servers.is_empty();
        let mut config = json!({"mcpServers": servers, "developerPrompt": text});
        if admit {
            config["admitSessionMcpServers"] = json!(true);
        }
        config
    }

    pub(super) fn check_admission(&self, result: &Value, trusted: bool) -> Result<(), String> {
        if trusted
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
            Some("connected") if has_tools && discovered => Ok(true),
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
                "Muse Code did not finish session setup within {} seconds. Start the session again.",
                STARTUP_WAIT.as_secs()
            ));
        }
        Ok(())
    }

    pub(super) fn retry_due(&mut self) -> bool {
        let due = self.retry.is_some_and(|retry| Instant::now() >= retry);
        if due {
            self.retry = None;
        }
        due
    }

    pub(super) fn open_failure(&self, error: &RpcError, resume: bool, trusted: bool) -> String {
        let data = error.data.as_ref().unwrap_or(&Value::Null);
        match (string(data, "reason"), string(data, "kind")) {
            (Some("session_mcp_name_conflict"), _) => format!(
                "Nexus sent these MCP servers: {}. Muse Code already has a server with one of these names. Rename or remove it in Muse Code's settings or the project's .mcp.json, or turn it off in Nexus.",
                self.mcp.names().join(", ")
            ),
            (Some("session_mcp_admission_unserved"), _) | (_, Some("experimentalRequired"))
                if !trusted && self.requires_nexus() =>
            {
                ADMISSION_REFUSAL.into()
            }
            _ => {
                let action = if resume { "resume" } else { "start" };
                format!("Muse Code could not {action} the session. {}", error.message)
            }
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
