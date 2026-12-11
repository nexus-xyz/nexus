// Not `super::*`: that brings `gpui_kit::test`, which takes the place of `#[test]`.
use super::{Before, ParkedDraft, can_save, carried, changed, edit_key};

fn before(text: &str, files: &[&str]) -> Before {
    Before {
        text: text.into(),
        files: files.iter().map(|name| name.to_string()).collect(),
    }
}

fn draft(text: &str) -> ParkedDraft {
    ParkedDraft {
        text: text.into(),
        ..Default::default()
    }
}

#[test]
fn the_edit_key_is_memory_only_and_apart_from_the_sessions() {
    let key = edit_key("t_1", 7);
    // `drafts/model.rs` never writes a `draft-` key to the disk.
    assert!(key.starts_with("draft-"), "{key}");
    assert_ne!(key, "t_1");
    assert_ne!(key, edit_key("t_1", 8));
    assert_ne!(key, edit_key("t_2", 7));
}

#[test]
fn an_unchanged_save_changes_nothing() {
    let was = before("Run the tests", &["a.log"]);
    assert!(!changed(&was, "Run the tests  ", &["a.log".into()], 0));
    assert!(changed(&was, "Run the tests, then lint", &["a.log".into()], 0));
    assert!(changed(&was, "Run the tests", &[], 0));
    assert!(changed(&was, "Run the tests", &["a.log".into()], 1));
}

#[test]
fn save_needs_words_or_a_file_and_no_attach_in_flight() {
    assert!(can_save("Hi", 0, 0, false));
    assert!(can_save("  ", 1, 0, false));
    assert!(!can_save("  ", 0, 0, false));
    assert!(!can_save("Hi", 0, 1, false));
    assert!(!can_save("Hi", 0, 0, true));
}

#[test]
fn a_message_that_left_the_queue_keeps_the_edit_first_and_the_draft_after() {
    assert_eq!(carried(draft("edit"), draft("mine")).text, "edit\n\nmine");
    assert_eq!(carried(draft("edit"), draft("  ")).text, "edit");
    assert_eq!(carried(draft(""), draft("mine")).text, "mine");
}
