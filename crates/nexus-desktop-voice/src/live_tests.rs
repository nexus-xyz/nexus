//! The live call in a window with no display: fake ears, a fake agent API and a fake voice.

use std::cell::RefCell;

use std::rc::Rc;
use std::time::Duration;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::{AppContext as _, Entity, Keystroke, TestAppContext, VisualTestContext};
use nexus_desktop_core::agent::Message;

use super::{Heard, Hearing, Senses, Speaker, VoiceCall, VoiceEvent, VoiceState};
use nexus_desktop_models::agent::{Chunk, Stream};

#[derive(Default)]
struct World {
    ears: Vec<UnboundedSender<Heard>>,
    asks: Vec<(String, UnboundedSender<Chunk>)>,
    said: Vec<String>,
    more: Vec<String>,
    closed: bool,
    stops: usize,
    speaking: bool,
    /// The words the voice has begun, as it reports them.
    words: Option<usize>,
    /// The Gateway said the voice minutes are used up.
    used_up: bool,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<World>>);

impl Senses for Fake {
    fn hear(&self) -> Hearing {
        let (out, events) = unbounded();
        self.0.borrow_mut().ears.push(out);
        Hearing { events, _stop: None }
    }

    fn ask(&self, call: nexus_desktop_models::agent::Call) -> Stream {
        let nexus_desktop_models::agent::Call::Ask { body } = call else {
            panic!("only asks")
        };
        let (out, chunks) = unbounded();
        self.0.borrow_mut().asks.push((body, out));
        Stream { chunks, _stop: None }
    }
}

impl Speaker for Fake {
    fn speak(&mut self, text: &str) -> bool {
        let mut world = self.0.borrow_mut();
        world.said.push(text.to_string());
        world.speaking = true;
        true
    }

    fn more(&mut self, text: &str) {
        self.0.borrow_mut().more.push(text.to_string());
    }

    fn close(&mut self) {
        self.0.borrow_mut().closed = true;
    }

    fn stop(&mut self) {
        let mut world = self.0.borrow_mut();
        world.stops += 1;
        world.speaking = false;
    }

    fn speaking(&self) -> bool {
        self.0.borrow().speaking
    }

    fn progress(&self) -> super::super::speaker::Progress {
        super::super::speaker::Progress {
            words: self.0.borrow().words,
            ..Default::default()
        }
    }

    fn used_up(&self) -> bool {
        self.0.borrow().used_up
    }
}

impl Fake {
    fn hear(&self, heard: Heard) {
        let world = self.0.borrow();
        world
            .ears
            .last()
            .expect("open ears")
            .unbounded_send(heard)
            .expect("the call listens");
    }

    /// The agent API answers the last ask with `messages`, in conversation `c-1`.
    fn answer(&self, messages: serde_json::Value) {
        let done = serde_json::json!({ "status": 200, "conversation": "c-1", "messages": messages });
        let world = self.0.borrow();
        let (_, out) = world.asks.last().expect("an ask");
        for chunk in [
            Chunk::Head {
                status: 200,
                content_type: "text/event-stream".into(),
            },
            Chunk::Data(format!("event: done\ndata: {done}\n\n").into_bytes()),
            Chunk::End,
        ] {
            out.unbounded_send(chunk).expect("the call reads the answer");
        }
    }

    /// The agent API streams the last ask's answer as these text deltas, not done yet.
    fn stream(&self, deltas: &[&str]) {
        let world = self.0.borrow();
        let (_, out) = world.asks.last().expect("an ask");
        out.unbounded_send(Chunk::Head {
            status: 200,
            content_type: "text/event-stream".into(),
        })
        .expect("the call reads the answer");
        for delta in deltas {
            let data = serde_json::json!({ "delta": delta });
            out.unbounded_send(Chunk::Data(format!("event: text\ndata: {data}\n\n").into_bytes()))
                .expect("the call reads the answer");
        }
    }

    /// The streamed answer ends with `messages`.
    fn done(&self, messages: serde_json::Value) {
        let done = serde_json::json!({ "status": 200, "conversation": "c-1", "messages": messages });
        let world = self.0.borrow();
        let (_, out) = world.asks.last().expect("an ask");
        for chunk in [
            Chunk::Data(format!("event: done\ndata: {done}\n\n").into_bytes()),
            Chunk::End,
        ] {
            out.unbounded_send(chunk).expect("the call reads the answer");
        }
    }

    fn finish_speaking(&self) {
        self.0.borrow_mut().speaking = false;
    }
}

/// A window with a call whose ears opened, its state word settled, and every event it sent.
fn pane(
    cx: &mut TestAppContext,
) -> (
    Entity<VoiceCall>,
    Fake,
    Rc<RefCell<Vec<VoiceEvent>>>,
    &mut VisualTestContext,
) {
    open(cx, false)
}

/// [`pane`], for the Assistant or, with `session`, for a Code session.
fn open(
    cx: &mut TestAppContext,
    session: bool,
) -> (
    Entity<VoiceCall>,
    Fake,
    Rc<RefCell<Vec<VoiceEvent>>>,
    &mut VisualTestContext,
) {
    let fake = Fake::default();
    let (senses, speaker) = (fake.clone(), fake.clone());
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(nexus_desktop_ui::palette::Theme(
            nexus_desktop_ui::palette::Palette::for_choice(
                nexus_desktop_ui::palette::ThemeChoice::Dark,
                gpui_kit::WindowAppearance::Dark,
            ),
        ));
    });
    let cx = cx.add_empty_window();
    let pane = cx.update(|_, cx| {
        cx.new(|cx| match session {
            true => VoiceCall::for_place(Rc::new(senses), Box::new(speaker), "session", cx),
            false => VoiceCall::new(Rc::new(senses), Box::new(speaker), None, cx),
        })
    });
    let events = Rc::new(RefCell::new(Vec::new()));
    let seen = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&pane, move |_, event: &VoiceEvent, _| {
            seen.borrow_mut().push(event.clone())
        })
        .detach()
    });
    assert_eq!(fake.0.borrow().ears.len(), 1, "the microphone opens when voice starts");
    fake.hear(Heard::Opened);
    cx.run_until_parked();
    // "Starting…" holds, then "Listening…" does.
    for _ in 0..2 {
        cx.executor()
            .advance_clock(Duration::from_millis(super::composer::WORD_HOLD_MS as u64));
        cx.run_until_parked();
    }
    (pane, fake, events, cx)
}

fn state(pane: &Entity<VoiceCall>, cx: &mut VisualTestContext) -> VoiceState {
    pane.read_with(cx, |pane, _| pane.state())
}

fn word(pane: &Entity<VoiceCall>, cx: &mut VisualTestContext) -> &'static str {
    pane.read_with(cx, |pane, _| pane.word().word.text)
}

fn key(pane: &Entity<VoiceCall>, key: &'static str, box_empty: bool, cx: &mut VisualTestContext) -> bool {
    let keystroke = Keystroke::parse(key).expect("a key");
    pane.update(cx, |pane, cx| pane.key(&keystroke, box_empty, cx))
}

fn answered(events: &Rc<RefCell<Vec<VoiceEvent>>>) -> Vec<Vec<Message>> {
    events
        .borrow()
        .iter()
        .filter_map(|event| match event {
            VoiceEvent::Answered(messages) => Some(messages.clone()),
            _ => None,
        })
        .collect()
}

const WRITE: &str = r#"[{ "kind": "answer", "text": "Here's the text. Send it?", "model": "m" },
    { "kind": "pending_action", "card": "c1", "approveUrl": "https://nexus.example/a", "detail": "",
      "write": { "connector": "gmail", "operation": "send", "summary": "Text Ana, Dev and Sam", "effect": "write" } }]"#;

/// The pane after "Tell Ana, Dev and Sam about Friday." and Nexus's answer, speaking.
fn speaking(
    cx: &mut TestAppContext,
) -> (
    Entity<VoiceCall>,
    Fake,
    Rc<RefCell<Vec<VoiceEvent>>>,
    &mut VisualTestContext,
) {
    let (pane, fake, events, cx) = pane(cx);
    fake.hear(Heard::Turn("Tell Ana, Dev and Sam about Friday.".into()));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Thinking);
    fake.answer(serde_json::from_str(WRITE).expect("JSON"));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Speaking);
    (pane, fake, events, cx)
}

#[gpui_kit::test]
fn the_box_says_listening_once_the_ears_open_and_each_word_holds_300_ms(cx: &mut TestAppContext) {
    let (pane, fake, _, cx) = pane(cx);
    assert_eq!(word(&pane, cx), "Listening…");
    fake.hear(Heard::Turn("Is it raining?".into()));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Thinking);
    assert_eq!(
        word(&pane, cx),
        "Thinking…",
        "Listening held long enough: it changes at once"
    );
    pane.update(cx, |pane, cx| pane.toggle_mute(cx));
    cx.run_until_parked();
    assert_eq!(word(&pane, cx), "Thinking…", "a word holds 300 ms before the next");
    cx.executor()
        .advance_clock(Duration::from_millis(super::composer::WORD_HOLD_MS as u64));
    cx.run_until_parked();
    assert_eq!(word(&pane, cx), "Muted. Nexus can't hear you");
    let shown = pane.read_with(cx, |pane, _| pane.word());
    assert_eq!(shown.previous.map(|word| word.text), Some("Thinking…"));
}

#[gpui_kit::test]
fn a_spoken_turn_lands_at_once_and_its_answer_once_the_voice_is_done(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = speaking(cx);
    let body = fake.0.borrow().asks[0].0.clone();
    assert!(body.contains("Tell Ana, Dev and Sam about Friday."), "{body}");
    assert!(events.borrow().contains(&VoiceEvent::Heard {
        words: "Tell Ana, Dev and Sam about Friday.".into(),
        spoken: true,
    }));
    assert_eq!(
        fake.0.borrow().said,
        ["Here's the text. Send it? Text Ana, Dev and Sam. That needs your approval in the thread."]
    );
    assert!(events.borrow().contains(&VoiceEvent::Kept("c-1".into())));
    assert!(answered(&events).is_empty(), "the words never run ahead of the voice");
    assert!(pane.read_with(cx, |pane, _| pane.reveal().is_some()));
    // The voice ends: the answer and its approval card land, and the call rests on Needs you.
    fake.finish_speaking();
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::NeedsYou);
    let landed = answered(&events);
    assert!(
        matches!(landed.as_slice(), [messages] if matches!(messages.last(), Some(Message::PendingAction { card, .. }) if card == "c1")),
        "{landed:?}"
    );
    assert!(pane.read_with(cx, |pane, _| pane.reveal().is_none()));
    // The next turn continues the conversation.
    fake.hear(Heard::Turn("And book the Uber.".into()));
    cx.run_until_parked();
    let body = fake.0.borrow().asks[1].0.clone();
    assert!(body.contains("\"conversation\":\"c-1\""), "{body}");
}

#[gpui_kit::test]
fn a_code_sessions_turn_is_relayed_not_asked_and_its_answer_said(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = open(cx, true);
    fake.hear(Heard::Turn("Run the tests.".into()));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Thinking);
    assert!(
        fake.0.borrow().asks.is_empty(),
        "a session's turn never goes to the agent API"
    );
    let relayed = events.borrow().iter().find_map(|event| match event {
        VoiceEvent::Relay { turn, words } => Some((*turn, words.clone())),
        _ => None,
    });
    let (turn, words) = relayed.expect("the turn goes to the session");
    assert_eq!(words, "Run the tests.");
    assert!(
        !events
            .borrow()
            .iter()
            .any(|event| matches!(event, VoiceEvent::Heard { .. })),
        "the session's own thread shows the message"
    );
    pane.update(cx, |pane, cx| {
        pane.answered(
            turn,
            crate::call::VoiceReply::Said {
                say: "All tests pass.".into(),
                needs_you: false,
                messages: Vec::new(),
            },
            cx,
        )
    });
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Speaking);
    assert_eq!(fake.0.borrow().said, ["All tests pass."]);
}

#[gpui_kit::test]
fn space_talks_over_nexus_only_with_an_empty_box_and_it_rests_after_600_ms(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = speaking(cx);
    assert!(
        !key(&pane, "space", false, cx),
        "a space in typed words is the person's"
    );
    assert!(key(&pane, "space", true, cx));
    assert_eq!(state(&pane, cx), VoiceState::Interrupted);
    assert_eq!(
        word(&pane, cx),
        "Listening…",
        "a change from the keyboard shows at once, though the word before it has not held 300 ms"
    );
    assert_eq!(fake.0.borrow().stops, 1);
    assert_eq!(answered(&events).len(), 1, "the answer talked over lands");
    cx.executor().advance_clock(Duration::from_millis(YIELD_MS - 1));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Interrupted, "it yields 600 ms");
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    // The answer asked for a write: the call rests on Needs you, and the person's next words make it listen.
    assert_eq!(state(&pane, cx), VoiceState::NeedsYou);
    fake.hear(Heard::Words("and book".into()));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Listening);
    assert!(
        !key(&pane, "space", true, cx),
        "Space interrupts only while Nexus speaks"
    );
}

#[gpui_kit::test]
fn esc_ends_the_call_from_the_keyboard_and_lands_the_card(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = speaking(cx);
    assert!(key(&pane, "escape", false, cx));
    assert!(pane.read_with(cx, |pane, _| pane.ended() && pane.keyed()));
    assert_eq!(fake.0.borrow().stops, 1, "the voice stops at once");
    assert_eq!(answered(&events).len(), 1, "the write lands before the card");
    let events = events.borrow();
    let Some(VoiceEvent::Ended { summary, used_up }) = events.last() else {
        panic!("the call ended: {events:?}")
    };
    let summary = summary.as_ref().expect("a card");
    assert!(summary.acted && !used_up);
    assert_eq!(summary.done, ["Text Ana, Dev and Sam: waits for your approval"]);
}

#[gpui_kit::test]
fn an_answer_still_coming_lands_once_it_arrives(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = pane(cx);
    fake.hear(Heard::Turn("What's happening with dinner?".into()));
    cx.run_until_parked();
    pane.update(cx, |pane, cx| pane.end(cx));
    assert!(
        events
            .borrow()
            .iter()
            .all(|event| !matches!(event, VoiceEvent::Ended { .. }))
    );
    fake.answer(serde_json::json!([{ "kind": "answer", "text": "Booked: Nopa, Friday at 7:30.", "model": "m" }]));
    cx.run_until_parked();
    assert!(fake.0.borrow().said.is_empty(), "an answer after the end is not spoken");
    assert_eq!(answered(&events).len(), 1, "it lands in the thread");
    let events = events.borrow();
    let Some(VoiceEvent::Ended { summary, .. }) = events.last() else {
        panic!("the call ended")
    };
    let summary = summary.as_ref().expect("a card");
    assert_eq!(summary.turns.len(), 2);
    assert!(!summary.acted);
}

#[gpui_kit::test]
fn a_poor_connection_says_reconnecting_and_offers_text(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = pane(cx);
    fake.hear(Heard::Lost);
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::PoorConnection);
    assert_eq!(word(&pane, cx), "Reconnecting…");
    assert_eq!(
        pane.read_with(cx, |pane, _| pane.notice()),
        Some(super::composer::Notice::PoorConnection)
    );
    pane.update(cx, |pane, cx| pane.switch_to_text(cx));
    assert!(events.borrow().contains(&VoiceEvent::SwitchToText));
    assert!(
        pane.read_with(cx, |pane, _| pane.ended()),
        "switching to text ends the call"
    );
}

#[gpui_kit::test]
fn used_up_voice_minutes_end_the_call(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = speaking(cx);
    fake.0.borrow_mut().used_up = true;
    cx.executor().advance_clock(Duration::from_millis(40));
    cx.run_until_parked();
    assert!(pane.read_with(cx, |pane, _| pane.ended()));
    assert!(
        events
            .borrow()
            .iter()
            .any(|event| matches!(event, VoiceEvent::Ended { used_up: true, .. }))
    );
}

#[gpui_kit::test]
fn a_typed_turn_is_asked_and_lands_as_typed(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = pane(cx);
    pane.update(cx, |pane, cx| pane.type_words("Book the Uber", cx));
    cx.run_until_parked();
    assert!(fake.0.borrow().asks[0].0.contains("Book the Uber"));
    assert!(events.borrow().contains(&VoiceEvent::Heard {
        words: "Book the Uber".into(),
        spoken: false,
    }));
}

#[gpui_kit::test]
fn mute_closes_the_ears_and_says_so(cx: &mut TestAppContext) {
    let (pane, fake, _, cx) = pane(cx);
    pane.update(cx, |pane, cx| pane.toggle_mute(cx));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Muted);
    assert!(fake.0.borrow().ears[0].is_closed(), "the microphone closed");
    pane.update(cx, |pane, cx| pane.toggle_mute(cx));
    assert_eq!(fake.0.borrow().ears.len(), 2, "unmuting opens it again");
}

use super::super::call::YIELD_MS;

#[gpui_kit::test]
fn a_streamed_answer_is_said_sentence_by_sentence_and_revealed_as_it_is_said(cx: &mut TestAppContext) {
    let (pane, fake, events, cx) = pane(cx);
    fake.hear(Heard::Turn("Book the Uber.".into()));
    cx.run_until_parked();
    let body = fake.0.borrow().asks[0].0.clone();
    assert!(body.contains("\"voice\":true"), "the agent knows it is spoken: {body}");
    fake.stream(&["Sure. The Uber", " is about 64 dollars. Want"]);
    cx.run_until_parked();
    assert_eq!(
        state(&pane, cx),
        VoiceState::Speaking,
        "the first sentence speaks before the answer ends"
    );
    assert_eq!(fake.0.borrow().said, ["Sure."]);
    assert_eq!(fake.0.borrow().more, ["The Uber is about 64 dollars."]);
    assert!(!fake.0.borrow().closed);

    // The thread shows the words the voice began, and no more.
    fake.0.borrow_mut().words = Some(2);
    cx.executor().advance_clock(Duration::from_millis(40));
    cx.run_until_parked();
    let reveal = |cx: &mut VisualTestContext| {
        pane.read_with(cx, |pane, _| {
            pane.reveal().map(|reveal| (reveal.text.clone(), reveal.began.len()))
        })
    };
    assert_eq!(reveal(cx), Some(("Sure. The".to_string(), 2)));

    fake.done(
        serde_json::json!([{ "kind": "answer", "text": "Sure. The Uber is about 64 dollars. Want it?", "model": "m" }]),
    );
    cx.run_until_parked();
    assert_eq!(fake.0.borrow().more, ["The Uber is about 64 dollars.", "Want it?"]);
    assert!(fake.0.borrow().closed, "the voice ends once it said the rest");
    assert!(events.borrow().contains(&VoiceEvent::Kept("c-1".into())));
    fake.finish_speaking();
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    assert_eq!(state(&pane, cx), VoiceState::Listening);
    assert_eq!(reveal(cx), None, "once said, the answer is in the thread");
    assert_eq!(answered(&events).len(), 1);
}

#[path = "live_notes_tests.rs"]
mod notes;
