// Not `super::*`: that brings `gpui_kit::test`, which takes the place of `#[test]`.
// The edit's rules are tested in `nexus_desktop_models::queued_edit`.
use super::{ParkedDraft, carried};

fn draft(text: &str) -> ParkedDraft {
    ParkedDraft {
        text: text.into(),
        ..Default::default()
    }
}

#[test]
fn a_message_that_left_the_queue_keeps_the_edit_first_and_the_draft_after() {
    assert_eq!(carried(draft("edit"), draft("mine")).text, "edit\n\nmine");
    assert_eq!(carried(draft("edit"), draft("  ")).text, "edit");
    assert_eq!(carried(draft(""), draft("mine")).text, "mine");
}
