use super::*;

#[test]
fn paths_name_each_route_once_and_encode_segments() {
    assert_eq!(ORGANIZATION, "/v1/policies/organization");
    assert_eq!(CLAUDE, "/v1/policies/agents/claude");
    assert_eq!(CODEX, "/v1/policies/agents/codex");
    assert_eq!(CONTROLS, "/v1/policies/controls");
    assert_eq!(TEST, "/v1/policies/test");
    assert_eq!(REVIEW_EVENTS, "/v1/policies/review-events");
    assert_eq!(team("a b"), "/v1/policies/teams/a%20b");
    assert_eq!(team_controls("a/b"), "/v1/policies/teams/a%2Fb/controls");
}
