use super::*;

#[test]
fn paths_join_the_callers_filters() {
    assert_eq!(page("", 50), "/v1/audit?limit=50");
    assert_eq!(page("since=30d", 50), "/v1/audit?since=30d&limit=50");
    assert_eq!(page_after("", 50, "c%201"), "/v1/audit?limit=50&cursor=c%201");
    assert_eq!(
        page_after("since=30d", 50, "c"),
        "/v1/audit?since=30d&limit=50&cursor=c"
    );
    assert_eq!(export(""), "/v1/audit/export.csv");
    assert_eq!(export("since=30d"), "/v1/audit/export.csv?since=30d");
}
