//! A bot's chat holds the whole conversation: older pages load on request and stay. Shares `bots_tests.rs`'s fake
//! Gateway.

use gpui_kit::TestAppContext;
use nexus_client::bot_sessions::RunCard;
use serde_json::{Value, json};

use super::chat::{card, opened};
use super::*;
use crate::bots::chat_pages::{Older, SESSION_CARDS, merge};

/// Cards `brun_{from}` down to `brun_{to}`, newest first.
fn cards(from: usize, to: usize) -> Vec<Value> {
    (to..=from)
        .rev()
        .map(|n| card(&format!("brun_{n:03}"), "done", "hi"))
        .collect()
}

fn read(cards: Vec<Value>) -> Vec<RunCard> {
    cards
        .into_iter()
        .map(|card| serde_json::from_value(card).unwrap())
        .collect()
}

fn ids(cards: &[RunCard]) -> Vec<String> {
    cards.iter().map(|card| card.run.id.clone()).collect()
}

fn held(f: &Fixture, cx: &mut TestAppContext) -> (Vec<String>, Older) {
    f.bots.read_with(cx, |bots, _| {
        let chat = bots.chat("bot_a").ready().expect("the chat is open");
        (ids(&chat.cards), chat.older.clone())
    })
}

#[test]
fn a_new_read_keeps_the_older_cards_and_drops_one_taken_back() {
    let held = read(cards(5, 1));
    // brun_005 was taken back; brun_006 is new. The session now answers its newest three.
    let merged = merge(&held, read([cards(6, 6), cards(4, 3)].concat()));
    assert_eq!(
        ids(&merged),
        ["brun_006", "brun_004", "brun_003", "brun_002", "brun_001"]
    );
}

#[gpui_kit::test]
fn the_chat_asks_for_older_runs_page_by_page_until_none_are_left(cx: &mut TestAppContext) {
    let f = opened(cx, cards(100, 101 - SESSION_CARDS));
    let older = |path: &str| format!("/v1/bots/bot_a/runs?limit=50&before={path}");

    f.bots.update(cx, |bots, cx| bots.load_older("bot_a", cx));
    // A second ask while the first is out sends nothing.
    f.bots.update(cx, |bots, cx| bots.load_older("bot_a", cx));
    f.gateway.answer(
        &older("brun_051"),
        Ok(json!({ "runs": cards(50, 2), "nextBefore": "brun_002" })),
    );
    cx.run_until_parked();
    let (shown, state) = held(&f, cx);
    assert_eq!(shown.len(), 99);
    assert_eq!((state.count, state.before.as_deref()), (49, Some("brun_002")));

    f.bots.update(cx, |bots, cx| bots.load_older("bot_a", cx));
    f.gateway.answer(
        &older("brun_002"),
        Ok(json!({ "runs": cards(1, 1), "nextBefore": null })),
    );
    cx.run_until_parked();
    let (shown, state) = held(&f, cx);
    assert_eq!(shown.last().map(String::as_str), Some("brun_001"));
    assert_eq!((state.count, state.before), (50, None));

    let asks = f.gateway.paths().iter().filter(|path| path.contains("/runs?")).count();
    f.bots.update(cx, |bots, cx| bots.load_older("bot_a", cx));
    assert_eq!(
        f.gateway.paths().iter().filter(|path| path.contains("/runs?")).count(),
        asks
    );
}

#[gpui_kit::test]
fn a_chat_with_fewer_runs_than_a_session_holds_asks_for_nothing_older(cx: &mut TestAppContext) {
    let f = opened(cx, cards(3, 1));
    let before = f.gateway.paths().len();
    f.bots.update(cx, |bots, cx| bots.load_older("bot_a", cx));
    assert_eq!(f.gateway.paths().len(), before);
}
