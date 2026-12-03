use super::*;

#[test]
fn paths_name_each_route_once() {
    assert_eq!(APP, "/v1/github/app");
    assert_eq!(REPOSITORIES, "/v1/github/repositories");
}
