//! Taking back a message that waits for its bot, and skipping a trigger's waiting events. Shares `bots_tests.rs`'s fake Gateway.

use gpui_kit::TestAppContext;
use nexus_client::bots::BotRunStatus;
use nexus_client::error::CoreError;
use serde_json::{Value, json};

use super::*;
use crate::bots::queue::{SKIP_TRIES, SKIP_WAIT};

const SESSIONS: &str = "/v1/bots/bot_a/sessions";
const SESSION: &str = "/v1/bots/bot_a/sessions/bss_1";
const CANCEL: &str = "/v1/bots/bot_a/runs/brun_2/cancel";

fn card(id: &str, status: &str, text: &str) -> Value {
    json!({
        "id": id, "botId": "bot_a", "status": status, "queuedAt": "2026-12-12T12:00:00Z", "message": text,
        "botSessionId": "bss_1", "sessions": []
    })
}

/// bot_a's chat, with "two" waiting behind "one".
fn waiting(cx: &mut TestAppContext) -> Fixture {
    let f = fixture(cx);
    f.enter("acme", cx);
    f.gateway.answer("/v1/bots", Ok(listed()));
    cx.run_until_parked();
    f.bots.update(cx, |bots, cx| bots.open_chat("bot_a", cx));
    f.gateway
        .answer(SESSIONS, Ok(json!({ "id": "bss_1", "botId": "bot_a" })));
    cx.run_until_parked();
    let cards = [card("brun_2", "queued", "two"), card("brun_1", "running", "one")];
    f.gateway
        .answer(SESSION, Ok(json!({ "session": { "id": "bss_1" }, "runs": cards })));
    cx.run_until_parked();
    f.take_events();
    f
}

fn take_back(f: &Fixture, cx: &mut TestAppContext, edit: bool, answer: nexus_client::Result<Value>) {
    f.bots
        .update(cx, |bots, cx| bots.take_back("bot_a", "brun_2", edit, cx));
    assert!(f.bots.read_with(cx, |bots, _| bots.taking_back("brun_2")));
    f.gateway.answer(CANCEL, answer);
    cx.run_until_parked();
    assert!(!f.bots.read_with(cx, |bots, _| bots.taking_back("brun_2")));
}

fn status(f: &Fixture, cx: &mut TestAppContext) -> Option<BotRunStatus> {
    f.bots.read_with(cx, |bots, _| {
        let chat = bots.chat("bot_a").ready()?;
        chat.cards
            .iter()
            .find(|card| card.run.id == "brun_2")
            .map(|card| card.run.status)
    })
}

fn refused(status: u16) -> nexus_client::Result<Value> {
    Err(CoreError {
        status,
        message: "no".into(),
        code: None,
        interval: None,
        details: None,
    }
    .into())
}

#[gpui_kit::test]
fn a_message_taken_back_leaves_at_once_and_only_edit_brings_its_text(cx: &mut TestAppContext) {
    for (edit, text) in [(true, Some("two".to_string())), (false, None)] {
        let f = waiting(cx);
        take_back(&f, cx, edit, Ok(card("brun_2", "cancelled", "two")));
        assert_eq!(status(&f, cx), Some(BotRunStatus::Cancelled));
        let taken = BotsEvent::TakenBack {
            id: "bot_a".into(),
            text,
        };
        assert!(f.take_events().contains(&taken), "edit: {edit}");
    }
}

#[gpui_kit::test]
fn a_run_that_started_meanwhile_goes_on_and_the_box_says_so(cx: &mut TestAppContext) {
    let f = waiting(cx);
    take_back(&f, cx, true, refused(409));
    assert_eq!(
        status(&f, cx),
        Some(BotRunStatus::Queued),
        "the chat is read again for its state"
    );
    let events = f.take_events();
    assert!(
        !events.iter().any(|event| matches!(event, BotsEvent::TakenBack { .. })),
        "{events:?}"
    );
    f.bots.read_with(cx, |bots, _| {
        assert!(matches!(bots.sending("bot_a"), WriteState::Failed(line) if line.contains("already started")));
        assert!(bots.takes_back(), "another message can still be taken back");
    });
}

const SKIP: &str = "/v1/bots/bot_a/runs/brun_2/skip";

fn busy() -> nexus_client::Result<Value> {
    Err(CoreError {
        status: 409,
        message: "busy".into(),
        code: Some("bot_busy".into()),
        interval: None,
        details: None,
    }
    .into())
}

/// Skip, then answer each try with `answers` in turn, waiting out the pause between tries. Returns how many skips
/// Gateway was sent.
fn skip(f: &Fixture, cx: &mut TestAppContext, answers: Vec<nexus_client::Result<Value>>) -> usize {
    f.bots.update(cx, |bots, cx| bots.skip("bot_a", "brun_2", cx));
    for answer in answers {
        assert!(f.bots.read_with(cx, |bots, _| bots.skipping("brun_2")));
        f.gateway.answer(SKIP, answer);
        cx.run_until_parked();
        cx.executor().advance_clock(SKIP_WAIT);
        cx.run_until_parked();
    }
    assert!(!f.bots.read_with(cx, |bots, _| bots.skipping("brun_2")));
    f.gateway.paths().iter().filter(|path| *path == SKIP).count()
}

#[gpui_kit::test]
fn a_skip_gateway_finds_the_bot_busy_for_is_sent_again_and_goes_through(cx: &mut TestAppContext) {
    let f = waiting(cx);
    assert_eq!(skip(&f, cx, vec![busy(), busy(), Ok(json!({}))]), 3);
    // Gateway keeps a keyed answer: a try sent with an earlier try's key could only get `bot_busy` back.
    let keys = f.gateway.keys(SKIP);
    let fresh: std::collections::HashSet<_> = keys.iter().collect();
    assert_eq!(fresh.len(), keys.len(), "a try reused a key: {keys:?}");
    f.bots.read_with(cx, |bots, _| {
        assert!(!matches!(bots.sending("bot_a"), WriteState::Failed(_)))
    });
}

#[gpui_kit::test]
fn a_bot_busy_through_every_try_leaves_the_events_and_the_box_says_why(cx: &mut TestAppContext) {
    let f = waiting(cx);
    let tries = SKIP_TRIES as usize;
    assert_eq!(skip(&f, cx, (0..tries).map(|_| busy()).collect()), tries);
    f.bots.read_with(cx, |bots, _| {
        assert!(matches!(bots.sending("bot_a"), WriteState::Failed(line) if line.contains("busy")));
    });
}

const FRESH: &str = "/v1/bots/bot_a/sessions/bss_1/fresh";

#[gpui_kit::test]
fn start_fresh_asks_gateway_for_the_chats_session_then_reads_it_again(cx: &mut TestAppContext) {
    for (answer, failed) in [(Ok(json!({})), false), (refused(500), true)] {
        let f = waiting(cx);
        let reads = |f: &Fixture| f.gateway.paths().iter().filter(|path| *path == SESSION).count();
        let before = reads(&f);
        f.bots.update(cx, |bots, cx| bots.start_fresh("bot_a", cx));
        assert!(f.bots.read_with(cx, |bots, _| bots.starting_fresh("bot_a")));
        f.gateway.answer(FRESH, answer);
        cx.run_until_parked();
        assert!(!f.bots.read_with(cx, |bots, _| bots.starting_fresh("bot_a")));
        assert_eq!(f.gateway.keys(FRESH).len(), 1);
        assert!(reads(&f) > before, "the chat reads its session again");
        f.bots.read_with(cx, |bots, _| {
            assert_eq!(matches!(bots.sending("bot_a"), WriteState::Failed(_)), failed);
        });
    }
}

/// Company bot_a's conversation chat, begun, with one card in turn state `state`.
fn conversation(cx: &mut TestAppContext, state: &str) -> Fixture {
    let f = fixture(cx);
    f.enter("acme", cx);
    f.bots.update(cx, |bots, cx| bots.set_conversation_served(true, cx));
    let mut company = bot("bot_a", "custom", "Alpha");
    company["ownerKind"] = json!("company");
    f.gateway.answer("/v1/bots", Ok(json!({ "bots": [company] })));
    cx.run_until_parked();
    f.bots.update(cx, |bots, cx| bots.open_chat("bot_a", cx));
    f.gateway
        .answer(SESSIONS, Ok(json!({ "id": "bss_1", "botId": "bot_a" })));
    cx.run_until_parked();
    let mut turn = card("brun_2", "queued", "two");
    turn["turn"] = json!({ "kind": "message", "state": state, "group": "g_1" });
    let session = json!({ "id": "bss_1", "conversation": { "sessionId": "cs_c1", "generation": 1 } });
    f.gateway
        .answer(SESSION, Ok(json!({ "session": session, "runs": [turn] })));
    cx.run_until_parked();
    f
}

#[gpui_kit::test]
fn start_fresh_waits_until_nothing_of_the_conversation_is_under_way(cx: &mut TestAppContext) {
    let fresh = |f: &Fixture, cx: &mut TestAppContext| f.bots.read_with(cx, |bots, _| bots.can_start_fresh("bot_a"));
    let f = conversation(cx, "queued");
    assert!(fresh(&f, cx), "a turn that only waits goes to the new conversation");
    f.bots.update(cx, |bots, cx| bots.skip("bot_a", "brun_2", cx));
    assert!(!fresh(&f, cx), "a Skip on its way");
    for state in ["sending", "accepted", "stopping"] {
        let f = conversation(cx, state);
        assert!(!fresh(&f, cx), "a turn {state}");
    }
}

#[gpui_kit::test]
fn a_gateway_without_the_route_is_not_asked_again(cx: &mut TestAppContext) {
    let f = waiting(cx);
    take_back(&f, cx, false, refused(404));
    f.bots.read_with(cx, |bots, _| assert!(!bots.takes_back()));
}
