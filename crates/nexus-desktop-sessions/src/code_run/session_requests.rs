//! What a session's agent asks the person for, over the core protocol: the answer on the start card and on the action
//! card, and Undo of an action. The setup of an MCP server keeps the app's own review (`mcp_setup.rs`).
//!
//! None from a function here means that the engine did not do it, so the caller goes the older way
//! (`local_commands.rs`). An answer that may have arrived never goes twice.

use nexus_protocol::ops::{AnswerSessionRequest, UndoSessionAction};
use nexus_protocol::requests::{AnswerSessionRequestArgs, SessionRequestAnswer, StartPlace, UndoSessionActionArgs};
use nexus_protocol_client::Client;
use serde_json::Value;

use super::local_commands::change;
use super::related_sessions::refused;
use super::session_logs::SessionLogs;

impl SessionLogs {
    /// The older call `name`. None: it is none of these, or the engine did not do it.
    pub(super) async fn request_call(&self, name: &str, args: &Value) -> Option<Result<(), String>> {
        let session = args["threadId"].as_str()?.to_owned();
        let done = if name == "wb_app_action_undo" {
            let args = UndoSessionActionArgs {
                session,
                run: args["token"].as_str()?.into(),
                idempotency_key: Client::new_key(),
            };
            change::<UndoSessionAction>(&self.client()?, &args, || true).await
        } else {
            let args = AnswerSessionRequestArgs {
                session,
                answer: answer(name, args)?,
                request: args["requestId"].as_str()?.into(),
                idempotency_key: Client::new_key(),
            };
            change::<AnswerSessionRequest>(&self.client()?, &args, || true).await
        };
        match done {
            Ok(_) => Some(Ok(())),
            Err(not) => refused::<()>(not),
        }
    }
}

/// The answer that the older call `name` gives. None: it is no such call, or it says what the protocol has no word for.
fn answer(name: &str, args: &Value) -> Option<SessionRequestAnswer> {
    let remember = args["remember"].as_bool().unwrap_or_default();
    Some(match name {
        "wb_session_start_answer" => match args["choice"].as_str()? {
            "new" => SessionRequestAnswer::New {
                place: place(&args["location"])?,
                remember,
                later: place(&args["place"])?,
            },
            "here" => SessionRequestAnswer::Here { remember },
            _ => return None,
        },
        "wb_session_start_dismiss" => SessionRequestAnswer::Dismiss,
        "wb_app_action_answer" => match args["approve"].as_bool()? {
            true => SessionRequestAnswer::Approve,
            false => SessionRequestAnswer::Decline,
        },
        _ => return None,
    })
}

/// The place in an older call. Some(None): it names none. None: the protocol has no word for it.
fn place(older: &Value) -> Option<Option<StartPlace>> {
    match older.as_str() {
        None => Some(None),
        Some("local") => Some(Some(StartPlace::Computer)),
        Some("cloud") => Some(Some(StartPlace::Cloud)),
        Some("agent") => Some(Some(StartPlace::Agent)),
        Some(_) => None,
    }
}

#[cfg(test)]
#[path = "session_requests_tests.rs"]
mod tests;
