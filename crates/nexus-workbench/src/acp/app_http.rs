//! Opens the run's authenticated app server and reports whether the agent found its tools.

use std::sync::atomic::Ordering;

use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::Driver;
use crate::driver::Out;
use crate::event::WbEvent;
use crate::process::Spawn;
use crate::{Host, orchestra};

type Prepare = for<'a> fn(&'a dyn Host, &'a Spawn) -> BoxFuture<'a, Result<super::AppHttpProbe, String>>;

/// Launch and protocol settings for an ACP agent that receives the app's HTTP server.
#[derive(Debug)]
pub struct AppHttp {
    pub(crate) prepare: Prepare,
    /// Decide from the advertised capability and build version on both ACP initialize requests.
    pub(crate) supports: fn(bool, Option<&str>) -> bool,
    pub(crate) shell: &'static str,
    /// An agent whose shell is disabled in its spawn config must restart if the live probe disagrees.
    pub(crate) shell_disabled_at_launch: bool,
    /// Some agents discover MCP tools after replying to the opening request.
    pub(crate) discovery_notification: Option<&'static str>,
    pub(crate) shell_hook: Option<ShellHook>,
}

type DenyShell = fn(&str, &Value) -> Option<Value>;

/// A harness's native callback for denying shell commands when the shared terminal is available.
#[derive(Debug)]
pub(crate) struct ShellHook {
    pub advertised: fn(&Value) -> bool,
    pub names: &'static [&'static str],
    pub register: fn(&mut Value),
    pub deny: DenyShell,
}

pub(crate) fn requires_http_advertisement(advertised: bool, _: Option<&str>) -> bool {
    advertised
}

pub(crate) fn advertises_http(result: &Value) -> bool {
    result.pointer("/agentCapabilities/mcpCapabilities/http") == Some(&Value::Bool(true))
}

pub(crate) fn app_http_unavailable(agent: &str) -> String {
    format!("This {agent} version cannot take Nexus's subsession and terminal tools. Update {agent} to use them.")
}

pub(crate) fn app_http_unchecked(agent: &str) -> String {
    format!(
        "Nexus could not check {agent} this time. This session uses {agent}'s shell. Nexus will try again at the next start."
    )
}

impl Driver {
    pub(super) fn initialize_app_http(&mut self, result: &Value) -> Vec<Out> {
        let http = advertises_http(result);
        if let Some(probe) = &self.app_http_capability
            && (probe.supported != http || self.version.is_some() && probe.version != self.version)
        {
            probe.stale.store(true, Ordering::Relaxed);
        }
        let Some((tools, app)) = self.mcp.app_servers.session_tools.zip(self.profile.app_http) else {
            return vec![self.open_session()];
        };
        if !(app.supports)(http, self.version.as_deref()) {
            let text = app_http_unavailable(&self.profile.name);
            if app.shell_disabled_at_launch {
                return Self::fail(text);
            }
            self.mcp.app_servers.session_tools = None;
            self.mcp.servers.retain(|server| server["name"] != orchestra::SERVER);
            return vec![
                Out::AppToolsUnavailable,
                Out::Event(WbEvent::Notice { text }),
                self.open_session(),
            ];
        }
        self.app_shell_hook = tools.terminal && app.shell_hook.as_ref().is_some_and(|hook| (hook.advertised)(result));
        let mut out = Vec::new();
        if tools.terminal && app.shell_hook.is_some() && !self.app_shell_hook {
            let agent = &self.profile.name;
            let shell = app.shell;
            out.push(Out::Event(WbEvent::Notice {
                text: format!("This {agent} version can still run commands through {shell}. Update {agent} to route commands through Nexus's Terminal."),
            }));
        }
        out.push(self.open_session());
        out
    }

    pub(super) fn app_discovery_notice(&mut self) -> Option<Out> {
        let app = self.profile.app_http?;
        let tools = self.mcp.app_servers.session_tools?;
        if self.app_http_discovery.take()?.load(Ordering::Acquire) {
            return None;
        }
        let agent = &self.profile.name;
        let shell = app.shell;
        let status = if tools.terminal && (app.shell_disabled_at_launch || self.app_shell_hook) {
            format!(
                "The shared Terminal tab still works for your commands. {agent}'s {shell} tool is disabled for this run."
            )
        } else {
            format!("{agent} can still run commands in its own shell.")
        };
        Some(Out::Event(WbEvent::Notice {
            text: format!("{agent} has not connected to Nexus's app tools. {status}"),
        }))
    }

    pub(super) fn shell_hook_reply(&self, method: &str, message: &Value, rpc: &Value) -> Option<Out> {
        if !self.app_shell_hook {
            return None;
        }
        let params = &message["params"];
        if params["sessionId"].as_str() != self.session.as_deref() || self.session.is_none() {
            return None;
        }
        let hook = self.profile.app_http?.shell_hook.as_ref()?;
        let result = (hook.deny)(method, params)?;
        Some(Out::Reply(
            json!({"jsonrpc": "2.0", "id": rpc, "result": result}).to_string(),
        ))
    }
}
