//! The Gateway calls of the built-in `nexus` server, for a session Gateway owns: sent by the host, with the turn token.
//!
//! The token never enters the `--mcp` child ([`crate::mcp`]). For a run of a session Gateway owns, the child gets only
//! [`ENV`]. Before each Gateway tool call it asks the host on the run's socket to open the call (`{"open": {tool,
//! arguments}}`). The host asks the workbench for the call's token (`Workbench::turn_token_for`, which matches the
//! agent's open `Tool` of the turn under way), keeps it here under a handle it makes, and gives the child the handle
//! alone. Each Gateway request of that tool call then goes to the host (`{"call": handle, method, path, headers, apiKey,
//! body}`), which sends it to the run's Gateway with the token's header. The child closes the handle when the tool call
//! answers; the run's end closes the rest.
//!
//! The session is always the run credential's: the child never names one. A call that is not the turn's own gets
//! `direct`, and the child sends it itself, with no token.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use nexus_client::{ClientOptions, CoreError, Error, Method, Transport};
use nexus_workbench::Workbench;
use nexus_workbench::app_socket::Grant;
use serde_json::{Value, json};

/// What the child's requests say in `tools`.
pub(crate) const TOOLS: &str = "bot_turn";
/// Set in the built-in server's environment for a run of a session Gateway owns. A flag: it holds no secret.
pub(crate) const ENV: &str = "NEXUS_BOT_TURNS";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A tool call the host opened: its run, its session and the token it lends.
struct Open {
    run: String,
    thread: String,
    token: String,
}

/// The host's half: the workbench it asks for tokens, the Gateway of each run that sends through it, and the open calls.
#[derive(Default)]
pub(crate) struct BotTurns {
    bound: OnceLock<(Workbench, tokio::runtime::Handle)>,
    /// run → the Gateway it was started for.
    gateways: Mutex<HashMap<String, String>>,
    /// handle → its open call.
    open: Mutex<HashMap<String, Open>>,
}

impl BotTurns {
    /// The workbench whose sessions' tokens the host lends, and the runtime to ask it on.
    pub(crate) fn bind(&self, workbench: Workbench, runtime: tokio::runtime::Handle) {
        let _ = self.bound.set((workbench, runtime));
    }

    /// Whether run `run` of session `thread`, started for `gateway`, sends its Gateway tool calls through the host:
    /// Gateway owns the session.
    pub(crate) fn launch(&self, thread: &str, run: &str, gateway: &str) -> bool {
        let Some((workbench, _)) = self.bound.get() else {
            return false;
        };
        if !workbench.gateway_owned(thread) {
            return false;
        }
        lock(&self.gateways).insert(run.to_string(), gateway.to_string());
        true
    }

    /// The run ended: its open calls go.
    pub(crate) fn end_run(&self, run: &str) {
        lock(&self.gateways).remove(run);
        lock(&self.open).retain(|_, open| open.run != run);
    }

    /// The token for the host's own Gateway call for built-in tool `tool` of session `thread`, called with `arguments`
    /// (`Workbench::turn_token_for`). Blocks: call it off the runtime, as the socket's threads are.
    pub(crate) fn token_for(&self, thread: &str, tool: &str, arguments: &Value) -> Result<Option<String>, String> {
        let Some((workbench, runtime)) = self.bound.get() else {
            return Ok(None);
        };
        let server = nexus_workbench::mcp_servers::BUILTIN;
        runtime.block_on(workbench.turn_token_for(thread, server, tool, Some(arguments)))
    }

    /// One request of the child's, under the run credential's `grant`.
    pub(crate) fn answer(&self, grant: &Grant, message: &Value) -> Value {
        if let Some(open) = message.get("open") {
            return self.open(grant, open);
        }
        if let Some(handle) = message["close"].as_str() {
            let mut open = lock(&self.open);
            if open.get(handle).is_some_and(|open| open.run == grant.run) {
                open.remove(handle);
            }
            return json!({});
        }
        if let Some(handle) = message["call"].as_str() {
            return self.call(grant, handle, message);
        }
        json!({ "refused": "Unknown request." })
    }

    fn open(&self, grant: &Grant, open: &Value) -> Value {
        if !lock(&self.gateways).contains_key(&grant.run) {
            return json!({ "direct": true });
        }
        let tool = open["tool"].as_str().unwrap_or_default();
        match self.token_for(&grant.thread, tool, &open["arguments"]) {
            Ok(None) => json!({ "direct": true }),
            Ok(Some(token)) => {
                let handle = uuid::Uuid::new_v4().to_string();
                let call = Open {
                    run: grant.run.clone(),
                    thread: grant.thread.clone(),
                    token,
                };
                lock(&self.open).insert(handle.clone(), call);
                json!({ "call": handle })
            }
            Err(error) => json!({ "refused": error }),
        }
    }

    fn call(&self, grant: &Grant, handle: &str, message: &Value) -> Value {
        let token = lock(&self.open)
            .get(handle)
            .filter(|open| open.run == grant.run && open.thread == grant.thread)
            .map(|open| open.token.clone());
        let (Some(token), Some(gateway), Some((workbench, runtime))) =
            (token, lock(&self.gateways).get(&grant.run).cloned(), self.bound.get())
        else {
            return json!({ "refused": "This tool call has ended." });
        };
        // A call that outlives its turn, a fence or its session sends nothing more with the token.
        if !workbench.holds_turn_token(&grant.thread, &token) {
            lock(&self.open).remove(handle);
            return json!({ "refused": "This tool call has ended." });
        }
        let Ok(method) = Method::from_bytes(message["method"].as_str().unwrap_or_default().as_bytes()) else {
            return json!({ "refused": "Unknown method." });
        };
        let headers: Vec<(String, String)> = serde_json::from_value(message["headers"].clone()).unwrap_or_default();
        let api_key = message["apiKey"].as_str().map(String::from);
        let path = message["path"].as_str().unwrap_or_default();
        let body = message.get("body").filter(|body| !body.is_null()).cloned();
        let client = nexus_client::Client::new(ClientOptions {
            headers,
            client: Some(format!("host-mcp/{}", crate::VERSION)),
            ..crate::gateway::client_options(&gateway, api_key)
        })
        .with_header(nexus_client::bot_turn::HEADER, &token);
        match runtime.block_on(client.call(method, path, body)) {
            Ok(result) => json!({ "result": result }),
            Err(error) => json!({ "failure": failure(&error) }),
        }
    }
}

/// A failed Gateway call as the host hands it to the child.
pub(crate) fn failure(error: &Error) -> Value {
    match error {
        Error::Core(core) => json!({
            "status": core.status, "message": core.message, "code": core.code,
            "interval": core.interval, "details": core.details,
        }),
        Error::Transport(Transport::Timeout) => json!({ "transport": "timeout" }),
        Error::Transport(Transport::Unreachable(text)) => json!({ "transport": "unreachable", "text": text }),
        Error::Transport(Transport::Other(text)) => json!({ "transport": "other", "text": text }),
    }
}

/// The child's read of [`failure`].
pub(crate) fn from_failure(failure: &Value) -> Error {
    let text = failure["text"].as_str().unwrap_or_default().to_string();
    match failure["transport"].as_str() {
        Some("timeout") => Error::Transport(Transport::Timeout),
        Some("unreachable") => Error::Transport(Transport::Unreachable(text)),
        Some(_) => Error::Transport(Transport::Other(text)),
        None => CoreError {
            status: failure["status"].as_u64().unwrap_or(502) as u16,
            message: failure["message"].as_str().unwrap_or_default().to_string(),
            code: failure["code"].as_str().map(String::from),
            interval: failure["interval"].as_f64(),
            details: failure.get("details").filter(|details| !details.is_null()).cloned(),
        }
        .into(),
    }
}

#[cfg(test)]
#[path = "bot_turn_tests.rs"]
mod tests;
