use super::*;

#[test]
fn one_missing_reading_is_not_a_replaced_folder_but_two_are() {
    assert!(!replaced(Found::Same, Found::Missing));
    assert!(replaced(Found::Missing, Found::Missing));
    assert!(replaced(Found::Same, Found::Other));
    assert!(!replaced(Found::Missing, Found::Unknown));
}

#[test]
fn only_a_start_under_systemd_that_finds_another_host_exits_cleanly() {
    assert_eq!(serve_status(crate::files::ALREADY_RUNNING, true), 0);
    assert_eq!(serve_status(crate::files::ALREADY_RUNNING, false), 1);
    assert_eq!(serve_status("Could not listen on /x: denied", true), 1);
}
