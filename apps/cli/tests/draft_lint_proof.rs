//! Disposable: fails while clippy passes, so a full run cannot be green.

#[test]
fn fails_only_in_a_full_run() {
    assert_eq!(std::env::args().count(), 0);
}
