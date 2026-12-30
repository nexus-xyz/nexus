//! A Code session's call through the live call: "say more", "status" and spoken progress notes.

use nexus_desktop_models::code_blocks::{Block, ToolCall, ToolOutput};

use super::*;
use crate::fakes::user;
use crate::stream::{Answer, Ending};

/// The turns relayed to the session so far.
fn relayed(events: &Rc<RefCell<Vec<VoiceEvent>>>) -> Vec<(u64, String)> {
    events
        .borrow()
        .iter()
        .filter_map(|event| match event {
            VoiceEvent::Relay { turn, words } => Some((*turn, words.clone())),
            _ => None,
        })
        .collect()
}

fn finish(fake: &Fake, cx: &mut VisualTestContext) {
    fake.finish_speaking();
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
}

/// A session's call that asked "Explain the fix." and heard a long answer end: its brief was said, and cut.
fn after_a_cut_brief(
    cx: &mut TestAppContext,
) -> (
    Entity<VoiceCall>,
    Fake,
    Rc<RefCell<Vec<VoiceEvent>>>,
    &mut VisualTestContext,
) {
    let (pane, fake, events, cx) = open(cx, true);
    fake.hear(Heard::Turn("Explain the fix.".into()));
    cx.run_until_parked();
    let prose = (1..=12)
        .map(|n| format!("Point number {n} is about the parser."))
        .collect::<Vec<_>>()
        .join(" ");
    let answer = Answer {
        prose,
        end: Some(Ending::Done {
            quiet: "Done. The details are in the session.".into(),
        }),
        ..Answer::default()
    };
    pane.update(cx, |pane, cx| pane.relayed(1, answer, cx));
    cx.run_until_parked();
    assert_eq!(fake.0.borrow().said, ["Point number 1 is about the parser."]);
    assert_eq!(
        fake.0.borrow().more.last().map(String::as_str),
        Some("The rest is in the session.")
    );
    finish(&fake, cx);
    assert_eq!(state(&pane, cx), VoiceState::Listening);
    (pane, fake, events, cx)
}

#[gpui_kit::test]
fn say_more_after_a_cut_brief_says_the_rest_sentence_by_sentence_without_the_agent(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = after_a_cut_brief(cx);
    let spoken_before = fake.0.borrow().more.len();
    fake.hear(Heard::Turn("Say more.".into()));
    cx.run_until_parked();
    assert_eq!(relayed(&events).len(), 1, "the session never hears it");
    assert_eq!(state(&pane, cx), VoiceState::Speaking);
    let world = fake.0.borrow();
    let first = world.said.last().expect("a new utterance").clone();
    assert!(first.starts_with("Point number"), "{first}");
    let rest: Vec<&String> = world.more[spoken_before..].iter().collect();
    assert!(!rest.is_empty(), "one piece per sentence");
    assert!(rest.iter().all(|piece| piece.starts_with("Point number")), "{rest:?}");
    assert_eq!(
        rest.last().map(|piece| piece.as_str()),
        Some("Point number 12 is about the parser.")
    );
}

#[gpui_kit::test]
fn the_person_stops_the_rest_at_once(cx: &mut TestAppContext) {
    let (pane, fake, _, cx) = after_a_cut_brief(cx);
    fake.hear(Heard::Turn("Read the rest.".into()));
    cx.run_until_parked();
    let stops = fake.0.borrow().stops;
    fake.hear(Heard::Words("okay that is enough".into()));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Interrupted);
    assert_eq!(fake.0.borrow().stops, stops + 1, "the voice stops at once");
}

#[gpui_kit::test]
fn say_more_after_another_turn_goes_to_the_agent(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = after_a_cut_brief(cx);
    fake.hear(Heard::Turn("Thanks.".into()));
    cx.run_until_parked();
    pane.update(cx, |pane, cx| {
        pane.relayed(
            2,
            Answer {
                prose: "You're welcome.".into(),
                end: Some(Ending::Done { quiet: String::new() }),
                ..Answer::default()
            },
            cx,
        )
    });
    cx.run_until_parked();
    finish(&fake, cx);
    fake.hear(Heard::Turn("Continue.".into()));
    cx.run_until_parked();
    assert_eq!(
        relayed(&events).last(),
        Some(&(3, "Continue.".to_string())),
        "the cut brief is no longer the last thing said"
    );
}

fn bash(id: &str, command: &str, out: Option<&str>) -> Block {
    Block::Tool {
        call_id: id.into(),
        name: "Bash".into(),
        summary: command.into(),
        error: None,
        edit: None,
        images: Vec::new(),
        call: Box::new(ToolCall {
            id: id.into(),
            input: serde_json::json!({ "command": command }),
            output: out.map(|text| ToolOutput {
                text: text.into(),
                ..Default::default()
            }),
        }),
    }
}

#[gpui_kit::test]
fn status_while_the_agent_works_says_its_step_at_once(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = open(cx, true);
    fake.hear(Heard::Turn("Fix the test.".into()));
    cx.run_until_parked();
    let blocks = vec![user(1, "Fix the test."), bash("a", "cargo test", None)];
    pane.update(cx, |pane, cx| pane.session_moved(&blocks, cx));
    assert_eq!(state(&pane, cx), VoiceState::Thinking);
    fake.hear(Heard::Turn("What are you doing?".into()));
    cx.run_until_parked();
    assert_eq!(fake.0.borrow().said, ["Running the tests."]);
    assert_eq!(relayed(&events).len(), 1, "the agent is not disturbed");
    finish(&fake, cx);
    assert_eq!(state(&pane, cx), VoiceState::Thinking, "the agent still works");
}

#[gpui_kit::test]
fn a_progress_note_comes_only_with_the_setting_on(cx: &mut TestAppContext) {
    let (pane, fake, _, cx) = open(cx, true);
    fake.hear(Heard::Turn("Fix the test.".into()));
    cx.run_until_parked();
    let mut blocks = vec![user(1, "Fix the test."), bash("a", "cargo test", None)];
    pane.update(cx, |pane, cx| pane.session_moved(&blocks, cx));
    cx.executor().advance_clock(Duration::from_millis(25_000));
    blocks[1] = bash("a", "cargo test", Some("test result: ok. 3 passed; 0 failed"));
    pane.update(cx, |pane, cx| pane.session_moved(&blocks, cx));
    cx.run_until_parked();
    assert!(fake.0.borrow().said.is_empty(), "off by default");

    pane.update(cx, |pane, _| pane.speak_progress_notes(true));
    blocks.push(bash("b", "cargo test --all", None));
    pane.update(cx, |pane, cx| pane.session_moved(&blocks, cx));
    let last = blocks.len() - 1;
    blocks[last] = bash("b", "cargo test --all", Some("test result: FAILED. 1 failed"));
    pane.update(cx, |pane, cx| pane.session_moved(&blocks, cx));
    cx.run_until_parked();
    assert_eq!(fake.0.borrow().said, ["The tests failed."]);
    finish(&fake, cx);
    assert_eq!(state(&pane, cx), VoiceState::Thinking);
}

#[gpui_kit::test]
fn no_note_while_the_person_speaks(cx: &mut TestAppContext) {
    let (pane, fake, _, cx) = open(cx, true);
    pane.update(cx, |pane, _| pane.speak_progress_notes(true));
    fake.hear(Heard::Turn("Fix the test.".into()));
    cx.run_until_parked();
    let mut blocks = vec![user(1, "Fix the test."), bash("a", "cargo test", None)];
    pane.update(cx, |pane, cx| pane.session_moved(&blocks, cx));
    cx.executor().advance_clock(Duration::from_millis(25_000));
    fake.hear(Heard::Words("and also".into()));
    cx.run_until_parked();
    blocks[1] = bash("a", "cargo test", Some("ok. 0 failed"));
    pane.update(cx, |pane, cx| pane.session_moved(&blocks, cx));
    cx.run_until_parked();
    assert!(fake.0.borrow().said.is_empty(), "the person is mid-sentence");
}
