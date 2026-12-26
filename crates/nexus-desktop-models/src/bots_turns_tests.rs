//! What each turn of a conversation bot's chat did: its part of the conversation session's history. Shares
//! `bots_tests.rs`'s fake Gateway.

use gpui_kit::TestAppContext;
use nexus_client::bot_conversation::Turn;
use nexus_desktop_services::gateway_call::Verb;
use nexus_workbench::event::WbEvent;
use serde_json::{Value, json};

use super::*;
use crate::bots::chat::FOLLOW_EVERY;
use crate::bots::runs::{RunEvent, RunLog};
use crate::bots::turns::window;

const SESSIONS: &str = "/v1/bots/bot_a/sessions";
const SESSION: &str = "/v1/bots/bot_a/sessions/bss_1";
const CS: &str = "cs_c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1";
const CS_SESSION: &str = "/v1/sessions/cs_c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1";
const EVENTS: &str = "/v1/cloud/machines/cm_1/history/t_1/events";

/// Run `id` in `status`, a turn of `CS` from event `start` (when the machine took it) to `end` (when it ended).
fn turn_card(id: &str, status: &str, start: Option<i64>, end: Option<i64>) -> Value {
    json!({
        "id": id, "botId": "bot_a", "status": status, "queuedAt": "2026-12-12T12:00:00Z",
        "message": "check CI", "botSessionId": "bss_1", "sessions": [],
        "turn": { "kind": "message", "generation": 1, "startEvent": start, "endEvent": end, "state": "accepted" }
    })
}

/// The chat's session: conversation `CS`, generation 1.
fn detail(cards: Vec<Value>) -> Value {
    json!({
        "session": { "id": "bss_1", "conversation": { "sessionId": CS, "generation": 1, "enrolled": true } },
        "runs": cards
    })
}

fn opened(cx: &mut TestAppContext, cards: Vec<Value>) -> Fixture {
    let f = fixture(cx);
    f.enter("acme", cx);
    f.gateway.answer("/v1/bots", Ok(listed()));
    cx.run_until_parked();
    f.bots.update(cx, |bots, cx| bots.open_chat("bot_a", cx));
    f.gateway.answer(
        SESSIONS,
        Ok(json!({ "id": "bss_1", "botId": "bot_a", "conversation": { "sessionId": CS, "generation": 1 } })),
    );
    cx.run_until_parked();
    f.gateway.answer(SESSION, Ok(detail(cards)));
    cx.run_until_parked();
    f
}

fn events(after: i64) -> String {
    format!("{EVENTS}?after={after}&limit=500")
}

/// A history page of text events `first..=last`, each saying its own number.
fn page(first: i64, last: i64) -> Value {
    let events: Vec<Value> = (first..=last)
        .map(|seq| {
            let event = WbEvent::Text {
                id: format!("m{seq}"),
                text: format!("event {seq}"),
                parent: None,
            };
            json!({ "seq": seq, "at": seq * 1000, "body": serde_json::to_string(&event).unwrap_or_default() })
        })
        .collect();
    json!({ "enabled": true, "firstSeq": 1, "lastSeq": last, "events": events })
}

fn seqs(events: &[RunEvent]) -> Vec<i64> {
    events.iter().map(|event| event.0).collect()
}

fn turn_events(f: &Fixture, cx: &mut TestAppContext, run: &str) -> Vec<i64> {
    f.bots.read_with(cx, |bots, _| seqs(bots.turn_events("bot_a", run)))
}

fn follow(f: &Fixture, cx: &mut TestAppContext) {
    f.bots.update(cx, |bots, cx| bots.follow_runs("bot_a", cx));
    cx.run_until_parked();
}

/// Every call the chat made that was not a read.
fn writes(f: &Fixture) -> Vec<String> {
    f.gateway
        .sent
        .borrow()
        .iter()
        .filter(|(verb, _, _)| !matches!(verb, Verb::Get))
        .map(|(_, path, _)| path.clone())
        .collect()
}

#[test]
fn a_turn_holds_its_own_events_from_start_to_end_and_a_live_one_stops_before_the_next() {
    let log: Vec<RunEvent> = (1..=9).map(|seq| (seq, seq * 1000, None)).collect();
    let turn = |start: Option<i64>, end: Option<i64>| Turn {
        start_event: start,
        end_event: end,
        ..Default::default()
    };
    // Both ends belong to the turn, and two turns side by side share nothing.
    assert_eq!(seqs(window(&log, &turn(Some(2), Some(4)), Some(5))), [2, 3, 4]);
    assert_eq!(seqs(window(&log, &turn(Some(5), Some(7)), None)), [5, 6, 7]);
    // A turn read as still going stops before the next turn's first event, even when history already has it.
    assert_eq!(seqs(window(&log, &turn(Some(2), None), Some(6))), [2, 3, 4, 5]);
    // With no turn after it, a live turn takes what history has so far.
    assert_eq!(seqs(window(&log, &turn(Some(8), None), None)), [8, 9]);
    // A turn the machine has not taken yet has no events.
    assert!(window(&log, &turn(None, None), None).is_empty());
}

#[gpui_kit::test]
fn a_conversation_is_read_once_for_all_its_turns_and_reading_it_only_reads(cx: &mut TestAppContext) {
    let f = opened(
        cx,
        vec![
            turn_card("brun_2", "running", Some(4), None),
            turn_card("brun_1", "done", Some(1), Some(3)),
        ],
    );
    follow(&f, cx);
    f.gateway.answer(
        CS_SESSION,
        Ok(json!({ "id": CS, "state": "running", "machine": { "id": "cm_1" }, "threadId": "t_1" })),
    );
    cx.run_until_parked();
    f.gateway.answer(&events(0), Ok(page(1, 6)));
    cx.run_until_parked();

    assert_eq!(turn_events(&f, cx, "brun_1"), [1, 2, 3]);
    assert_eq!(turn_events(&f, cx, "brun_2"), [4, 5, 6]);
    let asked = f.gateway.paths();
    assert_eq!(
        asked.iter().filter(|path| *path == CS_SESSION).count(),
        1,
        "one read for both turns"
    );

    // The live turn is followed: the next read asks only for what came after.
    cx.executor().advance_clock(FOLLOW_EVERY);
    cx.run_until_parked();
    f.gateway.answer(&events(6), Ok(page(7, 7)));
    cx.run_until_parked();
    assert_eq!(turn_events(&f, cx, "brun_2"), [4, 5, 6, 7]);

    // Opening the chat and reading its conversation sent no message, no claim and no sign-in: the one write is the
    // chat's open-or-get of its session.
    assert_eq!(writes(&f), [SESSIONS]);
    assert!(
        f.gateway.paths().iter().all(|path| !path.contains("/wake")),
        "reading never wakes the machine"
    );
}

#[gpui_kit::test]
fn a_turn_stops_through_its_bot_once_it_is_on_its_way_to_the_bots_machine(cx: &mut TestAppContext) {
    let with_state = |state: &str| {
        let mut card = turn_card("brun_1", "running", None, None);
        card["turn"]["state"] = json!(state);
        card
    };
    let stop = "/v1/bots/bot_a/runs/brun_1/stop";
    let f = opened(cx, vec![with_state("leased")]);
    f.bots.update(cx, |bots, cx| bots.stop_run("bot_a", "brun_1", cx));
    assert!(
        writes(&f).iter().all(|path| path != stop),
        "a leased turn has no Stop yet"
    );

    f.bots.update(cx, |bots, cx| bots.open_chat("bot_a", cx));
    f.gateway.answer(SESSION, Ok(detail(vec![with_state("sending")])));
    cx.run_until_parked();
    f.bots.update(cx, |bots, cx| bots.stop_run("bot_a", "brun_1", cx));
    assert!(writes(&f).iter().any(|path| path == stop), "the bot's stop route");
    assert!(
        writes(&f).iter().all(|path| !path.starts_with("/v1/sessions/")),
        "never the conversation session's own stop, which would end every turn"
    );
    // A second press before Gateway answers sends nothing more.
    f.bots.update(cx, |bots, cx| bots.stop_run("bot_a", "brun_1", cx));
    assert_eq!(writes(&f).iter().filter(|path| *path == stop).count(), 1);

    // The turn ended first, so Gateway refuses: the card says how it ended, with no failed Stop under it.
    let conflict = nexus_client::error::CoreError {
        status: 409,
        message: "no".into(),
        code: None,
        interval: None,
        details: None,
    };
    f.gateway.answer(stop, Err(conflict.into()));
    cx.run_until_parked();
    f.bots
        .read_with(cx, |bots, _| assert_eq!(bots.stopping("brun_1"), &WriteState::Idle));
}

#[gpui_kit::test]
fn a_shown_conversation_reads_its_chat_while_idle_and_never_sends_anything(cx: &mut TestAppContext) {
    let f = fixture(cx);
    f.enter("acme", cx);
    let mut company = bot("bot_a", "custom", "Alpha");
    company["ownerKind"] = json!("company");
    f.gateway.answer("/v1/bots", Ok(json!({ "bots": [company] })));
    cx.run_until_parked();
    f.bots.update(cx, |bots, cx| bots.set_conversation_served(true, cx));
    let watch = f.bots.update(cx, |bots, cx| {
        bots.open_chat("bot_a", cx);
        bots.watch_chat("bot_a", cx)
    });
    f.gateway
        .answer(SESSIONS, Ok(json!({ "id": "bss_1", "botId": "bot_a" })));
    cx.run_until_parked();
    f.gateway
        .answer(SESSION, Ok(detail(vec![turn_card("brun_1", "done", Some(1), Some(2))])));
    cx.run_until_parked();
    let reads = |f: &Fixture| f.gateway.paths().iter().filter(|path| *path == SESSION).count();
    assert_eq!(reads(&f), 1);

    // Nothing is live, but the chat shows: a trigger's turn may come in. With no window focused, at the unfocused pace.
    let idle = crate::bots::chat::IDLE_EVERY.max(nexus_desktop_services::wakeups::UNFOCUSED);
    cx.executor().advance_clock(idle);
    cx.run_until_parked();
    assert_eq!(reads(&f), 2, "the idle chat reads again");
    f.gateway
        .answer(SESSION, Ok(detail(vec![turn_card("brun_1", "done", Some(1), Some(2))])));
    cx.run_until_parked();

    // The page went to another tab: the chat stops reading.
    drop(watch);
    cx.executor().advance_clock(idle * 3);
    cx.run_until_parked();
    assert_eq!(reads(&f), 2, "no watch, no reads");
    assert_eq!(writes(&f), [SESSIONS], "no claim, message, stop or sign-in");
}

#[gpui_kit::test]
fn a_late_reply_for_a_conversation_the_chat_let_go_of_changes_nothing(cx: &mut TestAppContext) {
    let f = opened(cx, vec![turn_card("brun_1", "running", Some(1), None)]);
    follow(&f, cx);
    f.bots
        .read_with(cx, |bots, _| assert_eq!(bots.conversation_log(CS), &RunLog::Reading));

    // Start fresh: the chat is read again, with a new conversation and none of the old one's turns.
    f.bots.update(cx, |bots, cx| bots.open_chat("bot_a", cx));
    f.gateway.answer(
        SESSION,
        Ok(json!({
            "session": { "id": "bss_1", "conversation": { "sessionId": "cs_c2", "generation": 2, "enrolled": true } },
            "runs": []
        })),
    );
    cx.run_until_parked();
    f.gateway.answer(
        CS_SESSION,
        Ok(json!({ "id": CS, "state": "running", "machine": { "id": "cm_1" }, "threadId": "t_1" })),
    );
    cx.run_until_parked();
    // The read that was already on its way comes back, late.
    f.gateway.answer(&events(0), Ok(page(1, 3)));
    cx.run_until_parked();

    f.bots
        .read_with(cx, |bots, _| assert_eq!(bots.conversation_log(CS), &RunLog::Unread));
    // Nothing follows the old conversation, though its last turn was live.
    let read = f.gateway.paths().iter().filter(|path| path.starts_with(EVENTS)).count();
    cx.executor().advance_clock(FOLLOW_EVERY * 3);
    cx.run_until_parked();
    let after = f.gateway.paths().iter().filter(|path| path.starts_with(EVENTS)).count();
    assert_eq!(after, read, "the old conversation is not read again");
}

/// A read of turns that already ended fails once (G47: a new conversation's first turn showed no answer). The chat
/// reads them again a little later, so the turn gets the bot's answer.
#[gpui_kit::test]
fn a_failed_read_of_turns_that_ended_is_tried_again(cx: &mut TestAppContext) {
    let f = opened(cx, vec![turn_card("brun_1", "done", Some(1), Some(3))]);
    follow(&f, cx);
    f.gateway.answer(CS_SESSION, offline());
    cx.run_until_parked();
    assert!(turn_events(&f, cx, "brun_1").is_empty());

    cx.executor().advance_clock(crate::bots::chat::RETRY_EVERY);
    cx.run_until_parked();
    f.gateway.answer(
        CS_SESSION,
        Ok(json!({ "id": CS, "state": "idle", "machine": { "id": "cm_1" }, "threadId": "t_1" })),
    );
    cx.run_until_parked();
    f.gateway.answer(&events(0), Ok(page(1, 3)));
    cx.run_until_parked();
    assert_eq!(turn_events(&f, cx, "brun_1"), [1, 2, 3]);
}
