use super::*;

const T0: i64 = 1_000_000;

fn working(now: &str, milestone: Option<&str>) -> Reading {
    Reading {
        working: true,
        now: Some(now.into()),
        milestone: milestone.map(String::from),
    }
}

fn rest() -> Vec<String> {
    vec!["Second point.".into(), "Third point.".into()]
}

#[test]
fn say_more_after_a_cut_brief_says_its_rest_once() {
    let mut notes = Notes::default();
    notes.brief_ended(rest());
    assert!(notes.offers_more("Read the rest."));
    assert!(!notes.offers_more("Fix it."));
    assert_eq!(notes.asked("Say more.", T0), Reply::Say(rest()));
    assert!(!notes.offers_more("Read the rest."), "taken");
    assert_eq!(
        notes.asked("Say more.", T0),
        Reply::Relay,
        "the rest was said: the agent hears it"
    );
}

#[test]
fn an_aside_beside_a_card_is_never_its_answer() {
    let mut notes = Notes::default();
    assert_eq!(
        notes.beside_card("Postgres."),
        None,
        "not an aside: it answers the card"
    );
    assert_eq!(notes.beside_card("Status?"), Some(Vec::new()), "nothing to say yet");
    notes.brief_ended(rest());
    assert_eq!(notes.beside_card("Say more."), Some(rest()));
    assert!(!notes.offers_more("Say more."), "taken");
    notes.read(working("Running the tests.", None));
    assert_eq!(
        notes.beside_card("What are you doing?"),
        Some(vec!["Running the tests.".into()])
    );
    assert_eq!(
        notes.beside_card("Say more."),
        Some(vec!["Running the tests.".into()]),
        "no rest left: the step"
    );
}

#[test]
fn say_more_with_no_cut_brief_goes_to_the_agent() {
    let mut notes = Notes::default();
    assert_eq!(notes.asked("Continue.", T0), Reply::Relay);
    notes.brief_ended(Vec::new());
    assert_eq!(
        notes.asked("Continue.", T0),
        Reply::Relay,
        "a brief said whole leaves nothing"
    );
}

#[test]
fn any_other_turn_ends_the_offer() {
    let mut notes = Notes::default();
    notes.brief_ended(rest());
    assert_eq!(notes.asked("Now fix the parser.", T0), Reply::Relay);
    assert_eq!(
        notes.asked("Say more.", T0),
        Reply::Relay,
        "the brief is no longer the last thing said"
    );
}

#[test]
fn status_says_the_step_at_once_in_a_place_with_steps() {
    let mut notes = Notes::default();
    assert_eq!(
        notes.asked("Status?", T0),
        Reply::Relay,
        "a chat has no steps: the agent answers"
    );
    assert_eq!(notes.during_work("Status?"), None);
    notes.read(working("Running the tests.", None));
    assert_eq!(
        notes.asked("What are you doing?", T0),
        Reply::Say(vec!["Running the tests.".into()])
    );
    assert_eq!(
        notes.during_work("What are you doing?"),
        Some("Running the tests.".into())
    );
    assert_eq!(notes.during_work("Use Postgres instead."), None, "not an aside");
    assert_eq!(
        notes.during_work("Say more."),
        Some("Running the tests.".into()),
        "no brief is cut while it works: say more is the step, never a steer"
    );
    notes.read(Reading::default());
    assert_eq!(notes.asked("Status", T0), Reply::Say(vec![IDLE.into()]));
}

#[test]
fn status_also_ends_the_offer() {
    let mut notes = Notes::default();
    notes.read(working("Running the tests.", None));
    notes.brief_ended(rest());
    assert!(matches!(notes.asked("Status", T0), Reply::Say(_)));
    assert_eq!(notes.asked("Say more.", T0), Reply::Relay);
}

#[test]
fn automatic_notes_are_off_by_default() {
    let mut notes = Notes::default();
    notes.asked("Fix the test.", T0);
    notes.read(working("Editing a.rs.", Some("Changed a.rs.")));
    assert_eq!(notes.due(true, T0 + 60_000), None);
}

#[test]
fn a_note_waits_20_seconds_of_quiet_and_comes_once() {
    let mut notes = Notes::default();
    notes.set_auto(true);
    notes.asked("Fix the test.", T0);
    notes.read(working("Editing a.rs.", Some("Changed a.rs.")));
    assert_eq!(notes.due(true, T0 + NOTE_GAP_MS - 1), None, "too soon after the ask");
    assert_eq!(notes.due(true, T0 + NOTE_GAP_MS), Some("Changed a.rs.".into()));
    assert_eq!(notes.due(true, T0 + NOTE_GAP_MS * 3), None, "said once");
    notes.read(working("Running the tests.", Some("The tests passed.")));
    assert_eq!(
        notes.due(true, T0 + NOTE_GAP_MS * 2 - 1),
        None,
        "20 s after the last note"
    );
    assert_eq!(notes.due(true, T0 + NOTE_GAP_MS * 2), Some("The tests passed.".into()));
}

#[test]
fn nexus_speaking_restarts_the_quiet() {
    let mut notes = Notes::default();
    notes.set_auto(true);
    notes.asked("Fix the test.", T0);
    notes.voiced(T0 + 15_000);
    notes.read(working("Editing a.rs.", Some("Changed a.rs.")));
    assert_eq!(notes.due(true, T0 + 25_000), None);
    assert_eq!(notes.due(true, T0 + 35_000), Some("Changed a.rs.".into()));
}

#[test]
fn never_while_the_person_speaks_or_the_call_is_not_thinking() {
    let mut notes = Notes::default();
    notes.set_auto(true);
    notes.asked("Fix the test.", T0);
    notes.read(working("Editing a.rs.", Some("Changed a.rs.")));
    let later = T0 + NOTE_GAP_MS * 2;
    notes.heard(true);
    assert_eq!(notes.due(true, later), None, "the person is talking");
    notes.heard(false);
    assert_eq!(notes.due(false, later), None, "speaking, waiting on a card, or resting");
    assert_eq!(
        notes.due(true, later),
        Some("Changed a.rs.".into()),
        "kept until it can be said"
    );
}

#[test]
fn a_new_turn_drops_a_note_not_said() {
    let mut notes = Notes::default();
    notes.set_auto(true);
    notes.asked("Fix the test.", T0);
    notes.read(working("Editing a.rs.", Some("Changed a.rs.")));
    notes.asked("Also the docs.", T0 + 1_000);
    assert_eq!(notes.due(true, T0 + NOTE_GAP_MS * 3), None);
}
