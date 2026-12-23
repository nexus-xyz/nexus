//! A Code session's call answers its cards with "Answer cards by voice" on: the answer goes through the session's
//! `wb_approve` with the card's request id, only while that card waits, and a risky one only after Touch ID. Off, the
//! card is only said, and spoken words go to the session as a message. Fake voice and session, no audio.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use core::prelude::v1::test;
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};
use nexus_desktop_core::vault_local::{Auth, Authenticator};
use serde_json::json;

use super::super::{Place, SessionCall};
use super::*;
use crate::code::Block;
use crate::voice::cards::{self, CardAnswer};
use crate::voice::fakes::{Recorder, relayed_pane, user};
use crate::workspace::machine_source::MachineSource;

const ID: &str = "s1";

type Calls = Arc<Mutex<Vec<(&'static str, Value)>>>;

/// Touch ID's answer, as the test sets it, and how often it was asked.
struct FakeTouch(Auth, Mutex<usize>);

impl Authenticator for FakeTouch {
    fn ask(&self, _: &str) -> Auth {
        *self.1.lock().unwrap() += 1;
        match &self.0 {
            Auth::Approved => Auth::Approved,
            Auth::Declined => Auth::Declined,
            Auth::Unavailable(why) => Auth::Unavailable(why.clone()),
        }
    }
}

/// A workspace on New session with a call in session [`ID`] that asked turn 1, cards `on` or off, and the session's
/// commands recorded.
fn setup(
    on: bool,
    cx: &mut TestAppContext,
) -> (
    Entity<Workspace>,
    Entity<VoicePane>,
    Recorder,
    Calls,
    &mut VisualTestContext,
) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let calls: Calls = Arc::default();
    let sent = calls.clone();
    let runs = crate::workspace::runs::Runs::deferred(
        "test-machine",
        Arc::new(move |command, args| {
            sent.lock().unwrap().push((command, args));
            let (send, receive) = futures::channel::oneshot::channel();
            send.send(Ok(Value::Null)).ok();
            receive
        }),
    );
    let (workspace, cx) = cx.add_window_view(move |window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace.auth = crate::workspace::Auth::SignedIn;
        workspace.view = View::NewCode;
        workspace.code_state.run_fixtures.insert(ID.into(), runs);
        workspace
    });
    let (pane, voice) = workspace.update_in(cx, |workspace, window, cx| {
        let (pane, voice) = relayed_pane(crate::voice::relay::SESSION, "Fix the test.", window, cx);
        pane.update(cx, |pane, _| pane.set_answers_cards(on));
        let subscription = cx.subscribe_in(&pane, window, |this: &mut Workspace, pane, event, window, cx| {
            super::super::on_event(this, pane, event, window, cx)
        });
        workspace.code_state.voice.call = Some(SessionCall {
            place: Place::Session(ID.into()),
            pane: pane.clone(),
            relay: Some(crate::voice::relay::Relay::new(1, 10)),
            chat: None,
            launching: None,
            away: None,
            card: None,
            _subscription: subscription,
        });
        (pane, voice)
    });
    (workspace, pane, voice, calls, cx)
}

fn bash(request_id: &str, command: &str) -> Block {
    Block::Approval {
        request_id: request_id.into(),
        tool: "Bash".into(),
        summary: command.into(),
        description: None,
        input: json!({ "command": command }),
        suggestions: Vec::new(),
        answer: None,
        review: Default::default(),
        moved: false,
        message: None,
    }
}

fn follow(workspace: &Entity<Workspace>, blocks: &[Block], cx: &mut VisualTestContext) {
    workspace.update(cx, |workspace, cx| {
        workspace.code_state.voice.follow(ID, blocks, None, cx)
    });
}

/// The voice ends what it was given: the pane hears it stopped.
fn voice_ends(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
}

/// The session's commands named `name`, waited for: the runner sends on its own runtime.
fn named(calls: &Calls, name: &str, count: usize, cx: &mut VisualTestContext) -> Vec<Value> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        let found: Vec<Value> = calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(each, _)| *each == name)
            .map(|(_, args)| args.clone())
            .collect();
        if found.len() >= count || std::time::Instant::now() >= deadline {
            return found;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[gpui_kit::test]
fn a_spoken_approve_answers_the_card_by_its_request_id(cx: &mut TestAppContext) {
    let (workspace, pane, voice, calls, cx) = setup(true, cx);
    follow(&workspace, &[user(11, "Fix the test."), bash("r1", "cargo test")], cx);
    assert!(
        voice.lines().iter().any(|line| line.contains("Should it go ahead?")),
        "read back: {:?}",
        voice.lines()
    );
    voice_ends(cx);
    pane.update(cx, |pane, cx| pane.type_words("Approve.", cx));
    let approved = named(&calls, "wb_approve", 1, cx);
    assert_eq!(approved.len(), 1, "{:?}", calls.lock().unwrap());
    assert_eq!(approved[0]["threadId"], ID);
    assert_eq!(approved[0]["requestId"], "r1");
    assert_eq!(approved[0]["decision"], "allow");
    assert!(
        named(&calls, "wb_send", 0, cx).is_empty(),
        "not a message to the session"
    );
}

#[gpui_kit::test]
fn a_spoken_answer_for_a_card_that_no_longer_waits_is_not_sent(cx: &mut TestAppContext) {
    let (workspace, pane, _voice, calls, cx) = setup(true, cx);
    follow(&workspace, &[user(11, "Fix the test."), bash("r1", "cargo test")], cx);
    voice_ends(cx);
    // The card was answered on the screen, and a newer one waits: the older id gets nothing.
    let mut answered = bash("r1", "cargo test");
    if let Block::Approval { answer, .. } = &mut answered {
        *answer = Some(Decision::Allow);
    }
    follow(
        &workspace,
        &[user(11, "Fix the test."), answered, bash("r2", "cargo build")],
        cx,
    );
    workspace.update_in(cx, |workspace, window, cx| {
        super::answer(workspace, &pane, 1, "r1", &CardAnswer::Deny, window, cx);
    });
    assert!(named(&calls, "wb_approve", 0, cx).is_empty());
}

#[gpui_kit::test]
fn a_risky_card_is_approved_only_after_touch_id(cx: &mut TestAppContext) {
    for (auth, sends) in [(Auth::Declined, 0), (Auth::Approved, 1)] {
        let (workspace, pane, voice, calls, cx) = setup(true, cx);
        let touch = Arc::new(FakeTouch(auth, Mutex::new(0)));
        workspace.update(cx, |workspace, _| {
            workspace.code_state.voice.confirm = Some(touch.clone() as Arc<dyn Authenticator>)
        });
        follow(
            &workspace,
            &[user(11, "Fix the test."), bash("r1", "gh pr merge 12")],
            cx,
        );
        assert!(
            voice.lines().iter().any(|line| line.contains("Touch ID")),
            "{:?}",
            voice.lines()
        );
        voice_ends(cx);
        pane.update(cx, |pane, cx| pane.type_words("Approve.", cx));
        let approved = named(&calls, "wb_approve", sends.max(1), cx);
        assert_eq!(*touch.1.lock().unwrap(), 1, "Touch ID asked once");
        assert_eq!(approved.len(), sends, "{:?}", calls.lock().unwrap());
    }
}

#[gpui_kit::test]
fn a_question_is_answered_with_the_option_the_words_name(cx: &mut TestAppContext) {
    let (workspace, pane, _voice, calls, cx) = setup(true, cx);
    let question = Block::Approval {
        request_id: "q1".into(),
        tool: "AskUserQuestion".into(),
        summary: "Which database?".into(),
        description: None,
        input: json!({ "questions": [{ "question": "Which database?", "options": [{ "label": "Postgres" }, { "label": "SQLite" }] }] }),
        suggestions: Vec::new(),
        answer: None,
        review: Default::default(),
        moved: false,
        message: None,
    };
    follow(&workspace, &[user(11, "Fix the test."), question], cx);
    voice_ends(cx);
    pane.update(cx, |pane, cx| pane.type_words("postgres.", cx));
    let approved = named(&calls, "wb_approve", 1, cx);
    assert_eq!(approved.len(), 1);
    assert_eq!(approved[0]["requestId"], "q1");
    assert_eq!(approved[0]["answers"], json!({ "Which database?": "Postgres" }));
    assert_eq!(approved[0]["message"], "Postgres");
}

#[gpui_kit::test]
fn off_the_card_is_only_said_and_words_go_to_the_session(cx: &mut TestAppContext) {
    let (workspace, pane, voice, calls, cx) = setup(false, cx);
    follow(&workspace, &[user(11, "Fix the test."), bash("r1", "cargo test")], cx);
    assert!(
        voice
            .lines()
            .iter()
            .any(|line| line.contains("The agent needs you in the session: cargo test.")),
        "{:?}",
        voice.lines()
    );
    assert!(!voice.lines().iter().any(|line| line.contains(cards::ASK_AGAIN)));
    voice_ends(cx);
    pane.update(cx, |pane, cx| pane.type_words("Approve.", cx));
    cx.run_until_parked();
    assert!(
        named(&calls, "wb_approve", 0, cx).is_empty(),
        "voice never answers a card"
    );
}
