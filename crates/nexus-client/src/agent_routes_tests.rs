use super::*;

#[test]
fn paths_name_each_route_once() {
    assert_eq!(ACCESS, "/v1/agents/access");
    assert_eq!(SESSIONS, "/v1/agents/sessions");
    assert_eq!(CLOUD_SESSIONS, "/v1/sessions");
}

#[test]
fn a_child_session_path_encodes_its_id() {
    assert_eq!(conversation_children("c_1"), "/v1/agents/conversations/c_1/children");
    assert_eq!(
        conversation_children("a/../b"),
        "/v1/agents/conversations/a%2F..%2Fb/children"
    );
    assert_eq!(session("cs_1"), "/v1/sessions/cs_1");
    assert_eq!(session("a/b"), "/v1/sessions/a%2Fb");
    assert_eq!(session_stop("cs_1"), "/v1/sessions/cs_1/stop");
    assert_eq!(
        cloud_history_events("cm_1", "t_1"),
        "/v1/cloud/machines/cm_1/history/t_1/events"
    );
    assert_eq!(session_messages("cs_1"), "/v1/sessions/cs_1/messages");
    assert_eq!(session_approvals("cs_1"), "/v1/sessions/cs_1/approvals");
    assert_eq!(session_take_over("cs_1"), "/v1/sessions/cs_1/take-over");
    assert_eq!(session_hand_back("a/b"), "/v1/sessions/a%2Fb/hand-back");
}

#[test]
fn an_agent_session_key_comes_only_from_gateways_answer() {
    assert_eq!(agent_session_token("ags_1"), "/v1/agents/sessions/ags_1/token");
    assert_eq!(agent_session_token("a/b"), "/v1/agents/sessions/a%2Fb/token");
    let answer = serde_json::json!({ "token": "nxa_abc.def", "expiresAt": "2026-12-11T00:00:00.000Z" });
    assert_eq!(agent_session_key(Some(&answer)).as_deref(), Some("nxa_abc.def"));
    // An older Gateway, or any other answer, leaves the sign-in's key in place.
    assert_eq!(agent_session_key(None), None);
    assert_eq!(agent_session_key(Some(&serde_json::json!({}))), None);
    assert_eq!(
        agent_session_key(Some(&serde_json::json!({ "token": "nx_person" }))),
        None
    );
    assert_eq!(agent_session_key(Some(&serde_json::json!({ "token": "nxa_" }))), None);
}
