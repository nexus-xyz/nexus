use super::*;

#[test]
fn paths_name_each_route_once() {
    assert_eq!(ACCESS, "/v1/agents/access");
    assert_eq!(SESSIONS, "/v1/agents/sessions");
}
