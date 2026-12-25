//! The agent sessions that an Assistant conversation started, and the paths that steer one.

use crate::url::enc;

/// `GET`: the sessions an Assistant conversation started.
pub fn conversation_children(conversation: &str) -> String {
    format!("/v1/agents/conversations/{}/children", enc(conversation))
}

/// `GET`: a session as Gateway has it. `DELETE`: deletes it with everything stored of it.
pub fn session(session: &str) -> String {
    format!("/v1/sessions/{}", enc(session))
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
