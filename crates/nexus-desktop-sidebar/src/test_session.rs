//! A Code session for this crate's tests, as the app's `session_keys::tests::session` builds it: at rest in
//! "project", titled by its id.

use nexus_session_types::code_sessions::CodeSession;

pub fn session(id: &str) -> CodeSession {
    let thread: nexus_session_types::event::ThreadSummary = serde_json::from_value(serde_json::json!({
        "id": id, "projectId": "project", "title": id, "agent": "claude", "model": null, "permissionMode": "default",
        "via": "subscription", "status": "idle", "costUsd": 0.0, "nexusSessions": [], "contextTokens": null,
        "contextWindow": null, "createdAt": 0, "updatedAt": 0, "archived": false,
    }))
    .expect("thread");
    CodeSession::of(thread)
}
