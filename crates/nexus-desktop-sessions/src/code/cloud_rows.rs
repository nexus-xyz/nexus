//! A cloud session as its row on the server tells it, for the sidebar until its machine is read.

use nexus_protocol::rows::SessionRow;
use nexus_protocol::wire::Time;
use nexus_workbench::event::{LimitStop, SessionAgent, ThreadStatus, ThreadSummary};

fn millis(time: &Time) -> Option<i64> {
    let time = chrono::DateTime::parse_from_rfc3339(&time.0).ok()?;
    Some(time.timestamp_millis())
}

/// Fills `session` with what `row` says. Its id, its project and its parent stay: the row has the server's own.
pub fn fill(session: &mut ThreadSummary, row: &SessionRow) {
    if !row.title.trim().is_empty() {
        session.title.clone_from(&row.title);
    }
    session.name = row.name.clone().filter(|name| !name.is_empty());
    if let Some(agent) = row.agent.as_deref().and_then(SessionAgent::parse) {
        session.agent = agent;
    }
    session.model.clone_from(&row.model);
    session.effort = row
        .effort
        .as_ref()
        .and_then(|effort| serde_json::from_value(effort.as_str().into()).ok());
    if let Some(mode) = row
        .mode
        .as_ref()
        .and_then(|mode| serde_json::from_value(mode.as_str().into()).ok())
    {
        session.permission_mode = mode;
    }
    session.fast = row.fast == Some(true);
    session.status = match (row.open_prompts, row.busy) {
        (1.., _) => ThreadStatus::Approval,
        (0, true) => ThreadStatus::Running,
        (0, false) => ThreadStatus::Idle,
    };
    session.created_at = millis(&row.created_at).unwrap_or(session.created_at);
    session.updated_at = millis(&row.updated_at).unwrap_or(session.updated_at);
    session.acted_at = row.acted_at.as_ref().and_then(millis);
    session.listed_at = row.attention_at.as_ref().and_then(millis);
    session.limited = row.limited.as_ref().map(|limited| LimitStop {
        resets_at: limited.resets_at.as_ref().and_then(millis),
        scheduled: limited.scheduled,
        credits: limited.credits,
    });
    if let Some(listing) = &row.listing {
        session.pinned = listing.pinned;
        // When it settled, the row does not say. Nothing shows that time.
        session.aside.settled_at = listing.settled.then_some(session.updated_at);
        session.aside.snoozed_until = listing.snoozed_until.as_ref().and_then(millis);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::code::{Aside, CodeSession, Status};

    #[test]
    fn a_row_gives_a_session_its_place_its_settings_and_its_state() {
        let mut session: ThreadSummary = serde_json::from_value(json!({
            "id": "t1", "projectId": "p1", "title": "Old", "agent": "claude", "model": null,
            "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
            "contextTokens": null, "contextWindow": null, "createdAt": 0, "updatedAt": 0, "archived": false,
        }))
        .expect("a session");
        let mut row = json!({
            "id": "cs_1", "kind": "code", "title": "Fix the login", "state": "running", "busy": true, "openPrompts": 0,
            "queued": 0, "where": {"kind": "cloud", "machine": "m1"}, "org": "org_1", "project": null, "agent": "codex",
            "model": "gpt", "parent": "cs_0", "archived": false, "createdAt": "1970-01-01T00:00:01Z",
            "updatedAt": "1970-01-01T00:00:03Z", "attentionAt": "1970-01-01T00:00:02Z", "effort": "high",
            "mode": "plan", "fast": true, "name": "login",
            "listing": {"pinned": true, "settled": true},
        });
        fill(&mut session, &serde_json::from_value(row.clone()).expect("a row"));
        assert_eq!((session.id.as_str(), session.parent_thread_id.as_deref()), ("t1", None));
        assert_eq!((session.created_at, session.listed_at), (1000, Some(2000)));
        let shown = CodeSession::of(session.clone());
        assert_eq!(
            (shown.title.as_str(), shown.name.as_deref()),
            ("Fix the login", Some("login"))
        );
        assert_eq!(
            (shown.agent, shown.model.as_deref()),
            (SessionAgent::Codex, Some("gpt"))
        );
        assert_eq!(
            (json!(shown.effort), json!(shown.mode), shown.fast),
            (json!("high"), json!("plan"), true)
        );
        assert!(shown.pinned && shown.status == Status::Running);
        assert_eq!(shown.shown_aside(5000, false), Some(Aside::Settled));

        row["openPrompts"] = json!(1);
        row["listing"] = json!({"pinned": false, "settled": false, "snoozedUntil": "1970-01-01T00:00:09Z"});
        fill(&mut session, &serde_json::from_value(row).expect("a row"));
        let shown = CodeSession::of(session);
        assert!(!shown.pinned && shown.status == Status::NeedsYou);
        assert_eq!(shown.shown_aside(5000, false), Some(Aside::Snoozed));
    }
}
