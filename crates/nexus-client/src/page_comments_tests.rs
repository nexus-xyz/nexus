use super::*;

#[test]
fn every_comment_route_hangs_off_the_page() {
    assert_eq!(list("pag_1"), "/v1/pages/pag_1/comments");
    assert_eq!(comment("pag_1", "pcm_2"), "/v1/pages/pag_1/comments/pcm_2");
    assert_eq!(ask("pag_1", "pcm_2"), "/v1/pages/pag_1/comments/pcm_2/ask");
    assert_eq!(ask_many("pag_1"), "/v1/pages/pag_1/comments/ask");
}

#[test]
fn ids_are_encoded() {
    assert_eq!(comment("a/b", "c d"), "/v1/pages/a%2Fb/comments/c%20d");
}
