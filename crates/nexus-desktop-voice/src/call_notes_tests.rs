//! The call's notes and its own answers, on a fake clock. States and transitions under test:
//!
//! - Thinking (a relayed turn open) --`note`--> Speaking --`spoken`--> Thinking.
//! - Speaking a note --prose `streamed`--> Speaking, the prose after the note --`spoken`--> Speaking the prose.
//! - Speaking a note --`interrupt`--> Interrupted (barge-in, as for any speech).
//! - Speaking a note --`relay_ended`--> Speaking, the last line after the note --`spoken`--> Speaking --> rest.
//! - Listening, NeedsYou, Speaking, Interrupted, Ended, a stale turn or the Assistant's call: `note` changes nothing.
//! - Thinking (a turn the call answers itself) --`answer_here`--> Speaking --`spoken`--> rest (Listening).
//! - Speaking its own answer --`interrupt`--> Interrupted: the rest stops at once.

use super::super::*;

const T0: i64 = 1_000;

fn said(text: &str) -> VoiceReply {
    VoiceReply::Said {
        say: text.into(),
        needs_you: false,
        messages: Vec::new(),
    }
}

/// A relayed call that listens, and has asked "Fix the test." as turn 1.
fn asked() -> Call {
    let mut call = Call::relayed(T0);
    call.start();
    call.ears_opened(1, T0);
    call.heard_turn("Fix the test.", T0);
    call.take_commands();
    assert_eq!(call.state(), VoiceState::Thinking);
    call
}

fn speak(turn: u64, text: &str) -> Command {
    Command::Speak {
        turn,
        text: text.into(),
    }
}

#[test]
fn a_note_while_the_agent_works_is_said_and_the_call_thinks_again() {
    let mut call = asked();
    assert_eq!(call.working_turn(), Some(1));
    assert!(call.note(1, "Changed parser.rs."));
    assert_eq!(
        call.take_commands(),
        [speak(1, "Changed parser.rs."), Command::Finish { turn: 1 }]
    );
    assert_eq!(call.state(), VoiceState::Speaking);
    assert_eq!(call.working_turn(), None, "speaking: no other note");
    call.spoken(1, T0 + 2_000);
    assert_eq!(call.state(), VoiceState::Thinking, "the agent still works");
    assert_eq!(call.working_turn(), Some(1));
}

#[test]
fn prose_that_comes_during_a_note_follows_it() {
    let mut call = asked();
    call.note(1, "Running the tests.");
    call.take_commands();
    call.streamed(1, "All tests pass.");
    assert!(call.take_commands().is_empty(), "the note ends first");
    call.spoken(1, T0 + 2_000);
    assert_eq!(call.take_commands(), [speak(1, "All tests pass.")]);
    assert_eq!(call.state(), VoiceState::Speaking);
    assert_eq!(call.caption().0, "Running the tests. All tests pass.");
}

#[test]
fn the_person_talks_over_a_note() {
    let mut call = asked();
    call.note(1, "Running the tests.");
    call.take_commands();
    call.heard_words("wait no stop please", T0 + 500);
    assert_eq!(call.state(), VoiceState::Interrupted);
    assert!(call.take_commands().contains(&Command::Hush));
}

#[test]
fn the_turns_end_during_a_note_is_said_after_it() {
    let mut call = asked();
    call.note(1, "Running the tests.");
    call.take_commands();
    call.relay_ended(1, said("Done. The details are in the session."), T0 + 1_000);
    assert!(call.take_commands().is_empty());
    call.spoken(1, T0 + 2_000);
    assert_eq!(
        call.take_commands(),
        [
            speak(1, "Done. The details are in the session."),
            Command::Finish { turn: 1 }
        ]
    );
    call.spoken(1, T0 + 4_000);
    assert_eq!(call.state(), VoiceState::Listening);
}

#[test]
fn a_note_changes_nothing_unless_the_call_thinks_on_its_open_turn() {
    // Listening: no turn.
    let mut call = Call::relayed(T0);
    call.start();
    call.ears_opened(1, T0);
    assert!(!call.note(0, "Changed a.rs."));
    assert_eq!(call.working_turn(), None);
    // Speaking the agent's prose.
    let mut call = asked();
    call.streamed(1, "I found it.");
    call.take_commands();
    assert!(!call.note(1, "Changed a.rs."));
    // Needs you: a card waits.
    let mut call = asked();
    call.waits(1, "The agent needs you in the session.");
    call.take_commands();
    call.spoken(1, T0 + 1_000);
    assert_eq!(call.state(), VoiceState::NeedsYou);
    assert!(!call.note(1, "Changed a.rs."));
    // A stale turn, and an ended call.
    let mut call = asked();
    assert!(!call.note(2, "Changed a.rs."));
    call.end(T0 + 1_000);
    assert!(!call.note(1, "Changed a.rs."));
    assert_eq!(call.working_turn(), None);
    // The Assistant's own call never relays.
    let mut call = Call::new(T0);
    call.start();
    call.ears_opened(1, T0);
    call.heard_turn("Hi.", T0);
    assert_eq!(call.working_turn(), None);
    assert!(!call.note(1, "Changed a.rs."));
}

#[test]
fn a_turn_the_call_answers_itself_is_said_piece_by_piece_then_it_listens() {
    let mut call = asked();
    call.relay_ended(1, said(""), T0);
    call.heard_turn("Say more.", T0 + 5_000);
    call.take_commands();
    assert_eq!(call.state(), VoiceState::Thinking);
    call.answer_here(2, &["Second point.".into(), "Third point.".into()], T0 + 5_000);
    assert_eq!(
        call.take_commands(),
        [
            speak(2, "Second point."),
            Command::More {
                turn: 2,
                text: "Third point.".into()
            },
            Command::Finish { turn: 2 }
        ]
    );
    assert!(!call.waits_for(2), "nothing else comes for it");
    call.spoken(2, T0 + 9_000);
    assert_eq!(call.state(), VoiceState::Listening);
    call.end(T0 + 10_000);
    let record = call.record().expect("ended");
    assert_eq!(
        record.turns.last().map(|turn| turn.text.as_str()),
        Some("Second point. Third point.")
    );
}

#[test]
fn the_person_stops_the_rest_at_once() {
    let mut call = asked();
    call.relay_ended(1, said(""), T0);
    call.heard_turn("Say more.", T0 + 5_000);
    call.take_commands();
    call.answer_here(2, &["Second point.".into(), "Third point.".into()], T0 + 5_000);
    call.take_commands();
    call.heard_words("wait no stop please", T0 + 6_000);
    assert_eq!(call.state(), VoiceState::Interrupted);
    assert!(call.take_commands().contains(&Command::Hush));
}
