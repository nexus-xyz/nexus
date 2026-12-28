//! The built-in server's half of `crate::app_relay::bot_turn`: in a run of a session Gateway owns, each Gateway tool
//! call is opened at the host, and its Gateway requests are sent by the host, which adds the turn token. The child
//! holds only the host's handle for the call, never the token.

use std::cell::RefCell;
use std::net::SocketAddr;
use std::time::Duration;

use nexus_client::{Method, Result, Transport};
use serde_json::{Value, json};

use crate::app_relay::bot_turn::{ENV, TOOLS, from_failure};

/// How long the child waits for the host: its wait for the agent's `Tool` and for the turn's token, then Gateway's
/// `bot_turn_starting` retries.
const WAIT: Duration = Duration::from_secs(120);

/// The run's socket, and the tool call open at the host now. The server answers one message at a time.
pub(crate) struct Forward {
    address: SocketAddr,
    credential: String,
    open: RefCell<Option<String>>,
}

impl Forward {
    /// Set only in a run of a session Gateway owns that has the host's socket.
    pub(crate) fn from_env() -> Option<Forward> {
        std::env::var_os(ENV)?;
        let (address, credential) = nexus_workbench::mcp_bridge::app_socket_env()?;
        Some(Forward {
            address,
            credential,
            open: RefCell::new(None),
        })
    }

    fn ask(&self, message: Value) -> std::result::Result<Value, String> {
        let request = json!({ "token": self.credential, "tools": TOOLS, "message": message });
        let reply = nexus_workbench::app_socket::relay(&self.address, &request, WAIT)?;
        serde_json::from_str(reply.trim()).map_err(|error| error.to_string())
    }

    /// Answers `message` with `handle`. A Gateway tool's call (one not in `local`) is opened at the host first and
    /// closed after. A call the host refuses gets the refusal as the tool's error.
    pub(crate) fn around(
        &self,
        message: &Value,
        local: &[nexus_client::mcp::LocalTool<'_>],
        handle: impl FnOnce() -> Option<Value>,
    ) -> Option<Value> {
        let tool = message["params"]["name"].as_str().unwrap_or_default();
        if message["method"] != "tools/call" || local.iter().any(|local| local.name == tool) {
            return handle();
        }
        let opened = self.ask(json!({ "open": { "tool": tool, "arguments": message["params"]["arguments"] } }));
        let call = match opened {
            Ok(reply) if reply["refused"].is_string() => {
                return Some(json!({ "jsonrpc": "2.0", "id": message["id"], "result": {
                    "content": [{ "type": "text", "text": reply["refused"] }], "isError": true } }));
            }
            Ok(reply) => reply["call"].as_str().map(String::from),
            // No answer from the host: the call goes as before, with no token.
            Err(_) => None,
        };
        let Some(call) = call else {
            return handle();
        };
        *self.open.borrow_mut() = Some(call.clone());
        let answer = handle();
        self.open.borrow_mut().take();
        let _ = self.ask(json!({ "close": call }));
        answer
    }

    /// One Gateway request: sent by the host while a call is open there; None when none is, and the child sends it.
    pub(crate) fn send(
        &self,
        api_key: Option<String>,
        headers: &[(String, String)],
        method: &Method,
        path: &str,
        body: Option<&Value>,
    ) -> Option<Result<Value>> {
        let call = self.open.borrow().clone()?;
        let mut message = json!({ "call": call, "method": method.as_str(), "path": path, "headers": headers,
                                  "apiKey": api_key });
        if let Some(body) = body {
            message["body"] = body.clone();
        }
        Some(match self.ask(message) {
            Ok(reply) if reply.get("result").is_some() => Ok(reply["result"].clone()),
            Ok(reply) if reply["failure"].is_object() => Err(from_failure(&reply["failure"])),
            Ok(reply) => Err(Transport::Other(reply["refused"].as_str().unwrap_or("no answer").to_string()).into()),
            Err(error) => Err(Transport::Other(error).into()),
        })
    }
}

#[cfg(test)]
#[path = "mcp_bot_turn_tests.rs"]
mod tests;
