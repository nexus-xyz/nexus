use super::*;

#[test]
fn paths_name_each_route_once_and_encode_segments() {
    assert_eq!(INBOX, "/v1/notifications");
    assert_eq!(UNREAD, "/v1/notifications?unread=true");
    assert_eq!(SETTINGS, "/v1/notifications/settings");
    assert_eq!(MONTH_REPORT, "/v1/notifications/settings/month-report");
    assert_eq!(ASK_OWNER, "/v1/notifications/ask-owner");
    assert_eq!(mark("n/1", "read"), "/v1/notifications/n%2F1/read");
}

#[test]
fn pages_put_the_cursor_before_the_unread_filter() {
    assert_eq!(page(None, false), "/v1/notifications");
    assert_eq!(page(None, true), "/v1/notifications?unread=true");
    assert_eq!(page(Some("a b"), false), "/v1/notifications?cursor=a%20b");
    assert_eq!(page(Some("c"), true), "/v1/notifications?cursor=c&unread=true");
    assert_eq!(unread_after("a b"), "/v1/notifications?unread=true&cursor=a%20b");
}
