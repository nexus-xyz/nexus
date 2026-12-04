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
}
