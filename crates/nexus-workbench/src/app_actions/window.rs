//! Window-backed actions: what an agent asks of a Nexus window, such as what it shows. The store's owner checks the
//! call and its targets here, then hands the window a typed [`WindowCommand`] through its host
//! ([`crate::Host::window`]): in the app, straight to the windows; in the background service, over the app's
//! connection (`nexus-host`'s `app_relay`, [`crate::app_socket::WINDOW_EVENT`]).
//!
//! The command goes to the window that shows the calling session, else to the window focused last. With no window
//! open, no window opens for it: the call is refused with `ui_unavailable`.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Outcome, Targets};
use crate::Workbench;
use crate::linked::{OrchCode, OrchError};

/// How long a window has to answer. A window command changes what is on screen at once, so a longer wait means the
/// app is stuck or gone.
pub const WAIT: Duration = Duration::from_secs(10);

/// What a window does for an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum WindowCommand {
    /// Answer what the window shows. Changes nothing.
    Read,
}

/// A window command for session `caller`: the window that shows it takes the command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowCall {
    pub caller: String,
    #[serde(flatten)]
    pub command: WindowCommand,
}

/// A window-backed runner: checks the call's arguments and targets, and answers the command the window runs.
pub type WindowRun = fn(&dyn Targets, &Map<String, Value>) -> Result<WindowCommand, OrchError>;

/// The refusal when no window takes the command.
pub fn unavailable() -> OrchError {
    OrchError::new(
        OrchCode::UiUnavailable,
        "No Nexus window is open. Ask the person to open Nexus, or do it without the window.",
    )
}

/// A window's answer as it travels back over the app's connection: `{"ok": result}` or `{"error": {code, message}}`.
pub fn to_reply(answer: &Result<Value, OrchError>) -> Value {
    match answer {
        Ok(result) => json!({ "ok": result }),
        Err(error) => json!({ "error": error }),
    }
}

/// A window's answer from [`to_reply`]'s form. Anything else is a failure: the app answered something it should not.
pub fn from_reply(reply: Value) -> Result<Value, OrchError> {
    if let Some(error) = reply.get("error") {
        return Err(serde_json::from_value(error.clone()).unwrap_or_else(|_| {
            OrchError::from("The Nexus window answered an error it did not explain.".to_string())
        }));
    }
    match reply {
        Value::Object(mut reply) if reply.contains_key("ok") => Ok(reply.remove("ok").unwrap_or(Value::Null)),
        _ => Err(OrchError::from("The Nexus window gave no answer.".to_string())),
    }
}

pub(super) fn read_args() -> Value {
    json!({"type": "object", "properties": {}, "additionalProperties": false})
}

/// `window.read`: what the window shows.
pub(super) fn read(_: &dyn Targets, _: &Map<String, Value>) -> Result<WindowCommand, OrchError> {
    Ok(WindowCommand::Read)
}

/// Runs window action `run` for session `caller` with `args`: the targets are checked here, then the window runs the
/// command. Blocking: the window may take up to [`WAIT`].
pub fn run_window(
    workbench: &Workbench,
    targets: &dyn Targets,
    caller: &str,
    run: WindowRun,
    args: &Map<String, Value>,
) -> Result<Outcome, OrchError> {
    let command = run(targets, args)?;
    let result = workbench.inner.host.window(WindowCall {
        caller: caller.to_string(),
        command,
    })?;
    Ok(Outcome {
        result,
        undo: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_socket::WindowRelayed;

    #[test]
    fn an_answer_and_a_refusal_cross_the_apps_connection_unchanged() {
        let done = Ok(json!({"view": {"kind": "settings"}}));
        assert_eq!(from_reply(to_reply(&done)), done);
        let refused = Err(unavailable());
        assert_eq!(from_reply(to_reply(&refused)), refused);
        // Anything else is the app's failure, never a result.
        for odd in [json!(null), json!({"result": 1}), json!({"error": "text"})] {
            assert_eq!(from_reply(odd).map_err(|error| error.code), Err(OrchCode::Failed));
        }
    }

    #[test]
    fn a_relayed_command_names_its_caller_and_organization() {
        let relayed = WindowRelayed {
            id: 7,
            scope: "gw|acme".into(),
            call: WindowCall {
                caller: "t1".into(),
                command: WindowCommand::Read,
            },
        };
        let payload = relayed.payload();
        assert_eq!(payload["call"], json!({"caller": "t1", "command": "read"}));
        assert_eq!(WindowRelayed::from_payload(&payload), Some(relayed.clone()));
        assert_eq!(WindowRelayed::from_payload(&json!({"id": 7, "scope": "gw|acme"})), None);
        let reply = relayed.reply(&Err(unavailable()));
        assert_eq!(reply["id"], 7);
        assert_eq!(reply["reply"]["error"]["code"], "ui_unavailable");
    }
}
