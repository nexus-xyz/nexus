use super::*;

#[test]
fn paths_name_each_route_once() {
    assert_eq!(STATUS, "/v1/guest/chat");
    assert_eq!(MESSAGES, "/v1/guest/chat/messages");
}
