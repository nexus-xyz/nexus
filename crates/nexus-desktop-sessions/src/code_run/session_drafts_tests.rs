use serde_json::json;

use super::*;

fn piece(id: &str, text: &str, offset: Option<u32>) -> CoreDelta {
    serde_json::from_value(json!({"id": id, "text": text, "offset": offset, "parent": null})).expect("a delta")
}

/// What a window shows of message `id` after `deltas`.
#[derive(Default)]
struct Window(String);

impl Window {
    fn takes(&mut self, deltas: Vec<Delta>) -> &str {
        for delta in deltas {
            match delta.offset {
                None => self.0 = delta.text,
                Some(offset) => {
                    assert_eq!(offset, units(&self.0));
                    self.0.push_str(&delta.text);
                }
            }
        }
        &self.0
    }
}

#[test]
fn text_shows_word_by_word() {
    let (mut drafts, mut window) = (Drafts::default(), Window::default());
    drafts.take(ReplyStreaming::Word, piece("m1", "Héllo 🦀", None), 0);
    assert_eq!(window.takes(drafts.news("t", 0)), "Héllo 🦀");
    drafts.take(ReplyStreaming::Word, piece("m1", " world", Some(8)), 10);
    assert_eq!(window.takes(drafts.news("t", 10)), "Héllo 🦀 world");
    assert!(drafts.news("t", 10).is_empty(), "nothing is said twice");
    drafts.take(ReplyStreaming::Word, piece("m1", "Rewritten", None), 20);
    assert_eq!(window.takes(drafts.news("t", 20)), "Rewritten");
    drafts.take(ReplyStreaming::Word, piece("m1", " lost", Some(99)), 30);
    assert_eq!(window.takes(drafts.news("t", 30)), "Rewritten");
}

#[test]
fn text_shows_paragraph_by_paragraph() {
    let (mut drafts, mut window) = (Drafts::default(), Window::default());
    let text = "One.\n\nTwo is not d";
    drafts.take(ReplyStreaming::Paragraph, piece("m1", text, None), 0);
    let first = window.takes(drafts.news("t", 0)).to_owned();
    assert!(
        first.starts_with("One.") && !first.contains("Two"),
        "the paragraph that is done: {first:?}"
    );
    // It paused here: what it holds shows on the clock.
    let due = drafts.wake_at(0).expect("held text is due");
    assert!(drafts.news("t", due - 1).is_empty());
    assert_eq!(window.takes(drafts.news("t", due)), text);
    assert_eq!(drafts.wake_at(due), None);
}

#[test]
fn a_whole_reply_waits_for_its_end() {
    let mut drafts = Drafts::default();
    drafts.begin(ReplyStreaming::Whole, vec![piece("m1", "One.\n\n", None)], 0);
    drafts.take(ReplyStreaming::Whole, piece("m1", "Two.\n\n", Some(6)), 10);
    assert!(drafts.news("t", 100_000).is_empty());
    assert_eq!(drafts.wake_at(10), None);
}

#[test]
fn what_streamed_before_the_watch_shows_at_once() {
    let (mut drafts, mut window) = (Drafts::default(), Window::default());
    drafts.begin(ReplyStreaming::Paragraph, vec![piece("m1", "Half a para", None)], 0);
    assert_eq!(window.takes(drafts.news("t", 0)), "Half a para");
}

#[test]
fn text_of_a_stopped_turn_stays_and_text_taken_back_goes() {
    let begun = || {
        let mut drafts = Drafts::default();
        drafts.take(ReplyStreaming::Whole, piece("m1", "So far", None), 0);
        drafts
    };
    // Stop: the engine has no more of the text, and the turn's end is still to come.
    let (mut stopped, mut window) = (begun(), Window::default());
    stopped.take(ReplyStreaming::Whole, piece("m1", "", None), 10);
    assert_eq!(window.takes(stopped.news("t", 10)), "So far");
    stopped.retire(DraftTarget::Lead);
    assert!(stopped.whole("t", "m1", None).is_none());

    // The agent took it back: the older push says so, before or after the protocol.
    let mut before = begun();
    before.take_back("m1", None);
    before.take(ReplyStreaming::Whole, piece("m1", "So far", None), 10);
    before.take(ReplyStreaming::Whole, piece("m1", "", None), 20);
    assert!(before.whole("t", "m1", None).is_none(), "a piece on its way is no text");
    let mut after = begun();
    after.take(ReplyStreaming::Whole, piece("m1", "", None), 10);
    after.take_back("m1", None);
    assert!(after.whole("t", "m1", None).is_none());
}
