//! Gateway's routes for the coding agents a person runs through Nexus: which agents the person may use, and the
//! agent sessions the organization has run.
//!
//! Not [`crate::agents`], which is how `nexus claude` and `nexus codex` launch. Each path is named once here. The
//! caller sends the call with its own transport and reads the answer as it always did.

use crate::url::enc;

/// `GET` and `PUT`: which coding agents the organization lets this person use.
pub const ACCESS: &str = "/v1/agents/access";
/// `GET`: the agent sessions the organization has run, newest first.
pub const SESSIONS: &str = "/v1/agents/sessions";

/// `GET`: the sessions an Assistant conversation started.
pub fn conversation_children(conversation: &str) -> String {
    format!("/v1/agents/conversations/{}/children", enc(conversation))
}

/// `POST`: starts a cloud session. `GET`: the person's cloud sessions.
pub const CLOUD_SESSIONS: &str = "/v1/sessions";

/// `GET`: one cloud session.
pub fn session(session: &str) -> String {
    format!("/v1/sessions/{}", enc(session))
}

/// `GET`: a page of a cloud machine's stored events for one thread (`after`, `before`, `limit`).
pub fn cloud_history_events(machine: &str, thread: &str) -> String {
    format!("/v1/cloud/machines/{}/history/{}/events", enc(machine), enc(thread))
}

/// `POST`: stops a session.
pub fn session_stop(session: &str) -> String {
    format!("/v1/sessions/{}/stop", enc(session))
}

/// `POST` `{ "text" }`: a message to a session.
pub fn session_messages(session: &str) -> String {
    format!("/v1/sessions/{}/messages", enc(session))
}

#[cfg(test)]
#[path = "agent_routes_tests.rs"]
mod tests;
