//! The side chat's voice call: each spoken turn goes out through the side chat's own send, as typed, the end of the
//! side agent's turn is said, and the end-of-call card goes in the side chat's log (`wb_voice_call`). Headless, with
//! the deferred Workbench of `lifecycle_tests.rs`.
use super::*;
use core::prelude::v1::test;
use futures::channel::oneshot;
use gpui_kit::TestAppContext;
use nexus_workbench::event::{TurnStatus, WbEvent};
use std::sync::{Arc, Mutex};

#[test]
fn the_voice_button_shows_while_the_side_chat_can_send() {
    assert!(offered(true, true, true));
    assert!(!offered(true, true, false), "not ready, or a card waits");
    assert!(!offered(true, false, true), "signed out");
    assert!(!offered(false, true, true), "a build without voice");
}

#[test]
fn a_spoken_turn_the_side_chat_cannot_take_is_refused_with_the_reason() {
    assert_eq!(refusal(true, false, None), None);
    assert!(refusal(false, false, None).is_some_and(|why| why.contains("isn't ready")));
    assert!(refusal(true, true, None).is_some_and(|why| why.contains("card")));
    assert_eq!(
        refusal(true, false, Some("The budget is used up.")),
        Some("The budget is used up.".into())
    );
}

/// Fake ears and voice: the tests type the turns (`VoicePane::type_words`).
struct Quiet;

impl crate::voice::pane::Senses for Quiet {
    fn hear(&self) -> crate::voice::Hearing {
        let (out, events) = futures::channel::mpsc::unbounded();
        std::mem::forget(out);
        crate::voice::Hearing { events, _stop: None }
    }

    fn ask(&self, _: crate::agent::Call) -> crate::agent::Stream {
        panic!("a side chat's call asks no agent API")
    }
}

impl crate::voice::speaker::Speaker for Quiet {
    fn speak(&mut self, _: &str) -> bool {
        true
    }
    fn stop(&mut self) {}
    fn speaking(&self) -> bool {
        false
    }
}

type Calls = Arc<Mutex<Vec<(&'static str, Value, oneshot::Sender<Result<Value, String>>)>>>;

fn recording(calls: &Calls) -> Runs {
    let calls = calls.clone();
    Runs::deferred_source(
        crate::workspace::runs::Source::Machine("machine".into()),
        Arc::new(move |name, args| {
            let (answer, read) = oneshot::channel();
            calls.lock().unwrap().push((name, args, answer));
            read
        }),
    )
}

fn args(calls: &Calls, name: &str) -> Option<Value> {
    calls
        .lock()
        .unwrap()
        .iter()
        .find(|(called, _, _)| *called == name)
        .map(|(_, args, _)| args.clone())
}

/// GPUI and the theme the pane draws with.
fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(crate::pages::Theme(crate::palette::Palette::for_choice(
            crate::palette::ThemeChoice::Dark,
            gpui_kit::WindowAppearance::Dark,
        )));
    });
}

fn summary() -> ThreadSummary {
    serde_json::from_value(
        json!({"id":"side","projectId":"p","title":"Side question","agent":"codex","model":null,
        "permissionMode":"default","via":"nexus","status":"idle","costUsd":0.,"nexusSessions":[],
        "createdAt":100,"updatedAt":100,"archived":false,"sideChat":true,"sourceThreadId":"parent"}),
    )
    .unwrap()
}

fn event(seq: i64, event: WbEvent) -> StoredEvent {
    StoredEvent {
        thread_id: "side".into(),
        seq,
        at: 110 + seq,
        event,
    }
}

/// A spoken turn goes out as Enter sends a typed message, while what was typed waits aside and comes back. The end of
/// the side agent's turn is then said, and ending the call leaves its card in the side chat's log.
#[gpui_kit::test]
fn a_spoken_turn_goes_through_the_side_chats_send_and_its_answer_is_said(cx: &mut TestAppContext) {
    init(cx);
    let calls: Calls = Arc::default();
    let runs = recording(&calls);
    let (chat, cx) = cx.add_window_view(|window, cx| SideChat::new(summary(), "Parent".into(), runs, window, cx));
    chat.update_in(cx, |chat, window, cx| {
        chat.input
            .update(cx, |input, cx| input.set_value("half typed", window, cx));
        chat.start_voice_with(Rc::new(Quiet), Box::new(Quiet), window, cx);
    });
    let pane = chat.read_with(cx, |chat, cx| chat.voice_pane(cx).expect("the pane opens"));
    pane.update(cx, |pane, cx| pane.type_words("Why did the test fail?", cx));
    cx.run_until_parked();
    let sent = args(&calls, "wb_send_files").expect("the side chat's send");
    assert_eq!(sent["threadId"], "side");
    assert_eq!(sent["text"], "Why did the test fail?", "the words, as typed");
    chat.read_with(cx, |chat, cx| {
        assert_eq!(
            chat.input.read(cx).value().as_ref(),
            "half typed",
            "the draft comes back"
        );
        let relay = chat.voice.call.as_ref().and_then(|call| call.relay.clone());
        assert_eq!(relay, Some(Relay::in_place(1, 0, PLACE)), "it waits for the answer");
    });
    // The side agent's turn ends: the call answers the spoken turn.
    chat.update_in(cx, |chat, window, cx| {
        let events = vec![
            event(
                1,
                WbEvent::User {
                    text: "Why did the test fail?".into(),
                    images: Vec::new(),
                    from: None,
                },
            ),
            event(
                2,
                WbEvent::Text {
                    id: "t".into(),
                    text: "A timeout in the fixture.".into(),
                    parent: None,
                },
            ),
            event(
                3,
                WbEvent::TurnEnd {
                    turn_id: "turn".into(),
                    status: TurnStatus::Completed,
                    cost_usd: None,
                    duration_ms: 10,
                    error: None,
                    cursor: None,
                },
            ),
        ];
        chat.apply_read(events, vec![summary()], window, cx);
        let call = chat.voice.call.as_ref().expect("the call goes on");
        assert_eq!(call.relay, None, "the turn is answered");
    });
    // The call ends: its card goes in the side chat's log.
    pane.update(cx, |pane, cx| pane.end(cx));
    cx.run_until_parked();
    let card = args(&calls, "wb_voice_call").expect("the card's typed event");
    assert_eq!(card["threadId"], "side");
    chat.read_with(cx, |chat, cx| assert!(chat.voice_pane(cx).is_none(), "the pane closes"));
}

/// A side chat waiting on a card does not take a spoken turn: the call says why, and nothing is sent.
#[gpui_kit::test]
fn a_side_chat_waiting_on_a_card_refuses_a_spoken_turn(cx: &mut TestAppContext) {
    init(cx);
    let calls: Calls = Arc::default();
    let runs = recording(&calls);
    let (chat, cx) = cx.add_window_view(|window, cx| SideChat::new(summary(), "Parent".into(), runs, window, cx));
    chat.update_in(cx, |chat, window, cx| {
        chat.request = Some("r1".into());
        chat.start_voice_with(Rc::new(Quiet), Box::new(Quiet), window, cx);
    });
    let pane = chat.read_with(cx, |chat, cx| chat.voice_pane(cx).expect("the pane opens"));
    pane.update(cx, |pane, cx| pane.type_words("Go on", cx));
    cx.run_until_parked();
    assert!(args(&calls, "wb_send_files").is_none(), "nothing sent");
    chat.read_with(cx, |chat, _| {
        assert_eq!(chat.voice.call.as_ref().and_then(|call| call.relay.clone()), None);
    });
    // Hidden, the side chat ends its call.
    chat.update_in(cx, |chat, window, cx| chat.active(false, window, cx));
    chat.read_with(cx, |chat, cx| assert!(chat.voice_pane(cx).is_none()));
}
