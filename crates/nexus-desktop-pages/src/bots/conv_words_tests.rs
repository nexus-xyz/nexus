use super::kind_words;

#[test]
fn an_events_kind_reads_as_words_and_an_empty_one_as_nothing() {
    assert_eq!(kind_words("pull_request.opened"), "Pull request opened");
    assert_eq!(kind_words("app-mention"), "App mention");
    assert_eq!(kind_words(""), "");
}
