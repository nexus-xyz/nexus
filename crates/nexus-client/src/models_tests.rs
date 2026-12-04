use super::*;

#[test]
fn paths_name_each_route_once() {
    assert_eq!(ALL, "/v1/models?status=all");
    assert_eq!(SUPPORTED, "/v1/models?status=supported");
}
