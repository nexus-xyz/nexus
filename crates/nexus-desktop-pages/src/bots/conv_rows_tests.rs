//! A conversation bot's chat as the page draws it: the event row and what it got, the fold of quiet turns, a worker's
//! card, the line that says where else an answer went, and Skip on a waiting event. Each opens at once under less
//! motion.

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use nexus_desktop_services::gateway_call::Verb;
use serde_json::{Value, json};

use super::super::BotPage;
use super::super::fixture::{self, Gateway, bot, click, draw};

/// Bot `bot_a` on credits, which Gateway runs as one conversation.
fn conversation_bot() -> Value {
    let mut bot = bot(None);
    bot["pays"] = json!("credits");
    bot
}

/// A card of the conversation, newest first as Gateway answers.
fn turn_card(id: &str, status: &str, at: &str, turn: Value, sessions: Value) -> Value {
    json!({
        "id": id, "botId": "bot_a", "status": status, "queuedAt": format!("2026-12-12T{at}:00Z"),
        "botSessionId": "bss_1", "sessions": sessions, "turn": turn
    })
}

/// A GitHub event's turn, done, with what the bot got.
fn event_turn() -> Value {
    json!({ "kind": "event", "generation": 1, "state": "done",
        "members": [{ "eventId": "ev_1", "event": { "source": "github", "kind": "pull_request.opened",
            "title": "#2243 opened", "payload": { "number": 2243, "author": "ana" } } }] })
}

/// An hourly check the bot ended with nothing to say.
fn quiet_turn() -> Value {
    json!({ "kind": "event", "generation": 1, "state": "done", "quiet": true, "quietReason": "Nothing new.",
        "members": [{ "event": { "source": "time", "kind": "tick", "title": "Check" } }] })
}

/// The page of the conversation bot on its chat with `cards`, with the conversation served.
fn conversation(
    cx: &mut TestAppContext,
    cards: Vec<Value>,
) -> (Entity<BotPage>, std::rc::Rc<Gateway>, &mut VisualTestContext) {
    let (page, gateway, cx) = fixture::open(cx, conversation_bot(), cards);
    page.update(cx, |page, cx| {
        page.bots.update(cx, |bots, cx| bots.set_conversation_served(true, cx))
    });
    draw(cx);
    (page, gateway, cx)
}

#[gpui_kit::test]
fn an_event_row_opens_what_the_bot_got_in_place_and_at_once_under_less_motion(cx: &mut TestAppContext) {
    let cards = vec![turn_card("brun_1", "done", "10:00", event_turn(), json!([]))];
    let (_, _, cx) = conversation(cx, cards);
    assert!(cx.debug_bounds("bot-event").is_some(), "the event sits in the chat");
    assert!(cx.debug_bounds("bot-event-payload").is_none());
    click(cx, "bot-event");
    // The fixture draws with less motion: the payload is there in full the frame after the click.
    let payload = cx
        .debug_bounds("bot-event-payload")
        .expect("the payload opens under the row");
    assert!(
        payload.size.height > gpui_kit::px(0.),
        "it opens at once, not over COLLAPSE"
    );
    click(cx, "bot-event");
    assert!(
        cx.debug_bounds("bot-event-payload").is_none(),
        "a second click closes it"
    );
}

#[gpui_kit::test]
fn quiet_checks_in_a_row_are_one_fold_that_opens_into_its_events(cx: &mut TestAppContext) {
    let cards = vec![
        turn_card("brun_3", "done", "12:00", quiet_turn(), json!([])),
        turn_card("brun_2", "done", "11:00", quiet_turn(), json!([])),
        turn_card("brun_1", "done", "10:00", quiet_turn(), json!([])),
    ];
    let (_, _, cx) = conversation(cx, cards);
    assert!(cx.debug_bounds("bot-quiet-fold").is_some(), "three quiet checks fold");
    assert!(cx.debug_bounds("bot-event").is_none(), "their rows hide in the fold");
    click(cx, "bot-quiet-fold");
    assert!(cx.debug_bounds("bot-event").is_some(), "the fold opens into its events");
    assert!(
        cx.debug_bounds("bot-quiet-line").is_some(),
        "each says why it was quiet"
    );
}

#[gpui_kit::test]
fn a_worker_the_bot_started_is_a_card_under_its_turn(cx: &mut TestAppContext) {
    let sessions = json!([{ "id": "cs_w", "role": "worker", "attempt": 1 }]);
    let cards = vec![turn_card("brun_1", "done", "10:00", event_turn(), sessions)];
    let (_, _, cx) = conversation(cx, cards);
    let event = cx.debug_bounds("bot-event").expect("the turn's event");
    let worker = cx.debug_bounds("bot-worker").expect("the worker's card");
    assert!(
        worker.top() >= event.bottom(),
        "the card sits under the turn that started it"
    );
}

#[gpui_kit::test]
fn an_answer_that_also_went_to_slack_says_where(cx: &mut TestAppContext) {
    let mut turn = event_turn();
    turn["posted"] = json!([{ "source": "slack", "target": "#nexus-bots" }]);
    let cards = vec![turn_card("brun_1", "done", "10:00", turn, json!([]))];
    let (_, _, cx) = conversation(cx, cards);
    assert!(cx.debug_bounds("bot-posted-line").is_some());
    assert!(
        cx.debug_bounds("bot-quiet-line").is_none(),
        "it said something, so no quiet line"
    );
}

/// A person's message `n` of the conversation's `generation`, done.
fn message_card(n: usize, generation: u32) -> Value {
    let turn = json!({ "kind": "message", "generation": generation, "state": "done" });
    let at = format!("{:02}:{:02}", n / 60, n % 60);
    let mut card = turn_card(&format!("brun_{n:03}"), "done", &at, turn, json!([]));
    card["message"] = json!(format!("message {n}"));
    card
}

#[gpui_kit::test]
fn a_new_generation_opens_under_a_new_conversation_divider(cx: &mut TestAppContext) {
    let cards = vec![message_card(3, 2), message_card(2, 1), message_card(1, 1)];
    let (_, _, cx) = conversation(cx, cards);
    let divider = cx
        .debug_bounds("bot-new-conversation")
        .expect("a divider where the generation changes");
    assert!(divider.size.height > gpui_kit::px(0.));
}

#[gpui_kit::test]
fn scrolling_to_the_top_loads_older_runs_and_keeps_the_view_in_place(cx: &mut TestAppContext) {
    // The session answers its newest 50 runs; 10 older ones wait in the runs list.
    let cards: Vec<Value> = (11..=60).rev().map(|n| message_card(n, 1)).collect();
    let (page, gateway, cx) = conversation(cx, cards);
    let older: Vec<Value> = (1..=10).rev().map(|n| message_card(n, 1)).collect();
    gateway.set(
        "/v1/bots/bot_a/runs?limit=50&before=brun_011",
        json!({ "runs": older, "nextBefore": null }),
    );
    let top = |page: &Entity<BotPage>, cx: &mut VisualTestContext| {
        page.read_with(cx, |page, _| page.transcript.list().list.logical_scroll_top().item_ix)
    };
    assert!(top(&page, cx) > 0, "the chat opens at its newest run");
    let held = |page: &Entity<BotPage>, cx: &mut VisualTestContext| {
        page.read_with(cx, |page, cx| {
            page.bots
                .read(cx)
                .chat("bot_a")
                .ready()
                .map_or(0, |chat| chat.cards.len())
        })
    };
    let column = cx.debug_bounds("bot-chat-column").expect("the chat");
    for _ in 0..40 {
        if held(&page, cx) > 50 {
            break;
        }
        cx.simulate_event(gpui_kit::ScrollEvent {
            position: column.center(),
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(800.))),
            ..Default::default()
        });
        draw(cx);
    }
    assert_eq!(held(&page, cx), 60, "the older runs joined the chat");
    draw(cx);
    assert!(
        top(&page, cx) > 0,
        "the rows that came in sit above the view, which stays where the person was"
    );
}

#[gpui_kit::test]
fn skip_on_a_waiting_event_asks_gateway_to_skip_its_group(cx: &mut TestAppContext) {
    let waiting = json!({ "kind": "event", "generation": 1, "state": "queued", "group": "trg_1",
        "members": [{ "event": { "source": "github", "kind": "pull_request.opened", "title": "#2244 opened" } }] });
    let working = json!({ "kind": "message", "generation": 1, "state": "accepted" });
    let mut busy = turn_card("brun_1", "running", "10:00", working, json!([]));
    busy["message"] = json!("check CI");
    let cards = vec![turn_card("brun_2", "queued", "10:05", waiting, json!([])), busy];
    let (_, gateway, cx) = conversation(cx, cards);
    gateway.set("/v1/bots/bot_a/runs/brun_2/skip", json!({ "skipped": ["brun_2"] }));
    assert!(
        cx.debug_bounds("bot-queue-event-brun_2").is_some(),
        "the event waits on the box"
    );
    click(cx, "bot-queue-skip-brun_2");
    let sent: Vec<(Verb, String)> = gateway
        .sent
        .borrow()
        .iter()
        .map(|(verb, path, _)| (*verb, path.clone()))
        .filter(|(_, path)| path.ends_with("/skip"))
        .collect();
    assert_eq!(sent, [(Verb::Post, "/v1/bots/bot_a/runs/brun_2/skip".to_string())]);
}
