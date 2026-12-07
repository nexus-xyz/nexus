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

/// `POST`: the coding agent's own key for one agent session, in place of the person's sign-in. Gateway answers
/// `{ "token", "expiresAt" }`. The key reaches only that session's model calls and usage report.
pub fn agent_session_token(session: &str) -> String {
    format!("/v1/agents/sessions/{}/token", enc(session))
}

/// The prefix of the key [`agent_session_token`] answers with.
pub const AGENT_SESSION_TOKEN_PREFIX: &str = "nxa_";

/// The key in an [`agent_session_token`] answer. `None` for any other answer, such as an older Gateway's 404: the
/// launch then keeps the sign-in's own key.
pub fn agent_session_key(answer: Option<&serde_json::Value>) -> Option<String> {
    answer
        .and_then(|answer| answer.get("token"))
        .and_then(serde_json::Value::as_str)
        .filter(|token| token.starts_with(AGENT_SESSION_TOKEN_PREFIX) && token.len() > AGENT_SESSION_TOKEN_PREFIX.len())
        .map(String::from)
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

/// `POST` `{ "requestId", "decision", "message"? }`: the person's answer to a session's open prompt, as its child
/// card relays it.
pub fn session_approvals(session: &str) -> String {
    format!("/v1/sessions/{}/approvals", enc(session))
}

/// `POST`: the person takes over a session their Assistant conversation started; the conversation relays none of
/// its prompts until they hand it back.
pub fn session_take_over(session: &str) -> String {
    format!("/v1/sessions/{}/take-over", enc(session))
}

/// `POST`: hands a session the person took over back to their Assistant conversation.
pub fn session_hand_back(session: &str) -> String {
    format!("/v1/sessions/{}/hand-back", enc(session))
}

#[cfg(test)]
#[path = "agent_routes_tests.rs"]
mod tests;
