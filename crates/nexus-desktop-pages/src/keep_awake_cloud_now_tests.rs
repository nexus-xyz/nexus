use gpui_kit::TestAppContext;
use serde_json::json;

use super::*;
use crate::keep_awake_cloud::State;
use crate::keep_awake_cloud::tests::{Server, open, wait_for};
use core::prelude::v1::test;

const NOW: i64 = 1_766_000_000_000;

/// A clock that names the minute after `NOW`, so the lines are the same in every time zone.
fn clock(ms: i64) -> String {
    format!("t+{}", (ms - NOW) / 60_000)
}

fn machine(state: &str) -> Machine {
    Machine {
        id: "m_1".into(),
        title: Some("Fix the login flow".into()),
        state: state.into(),
        ..Machine::default()
    }
}

#[test]
fn an_awake_machine_lists_its_holds_and_can_be_let_sleep() {
    let holds = ["npm run dev on port 5173, preview open".to_string()];
    let awake = row(&machine("ready"), Some(&holds), NOW, &clock);
    assert_eq!(awake.head, "Fix the login flow · Awake");
    assert_eq!((awake.tone, awake.action), (Tone::Awake, Some(Action::LetItSleep)));
    assert_eq!(awake.lines, holds);
}

#[test]
fn a_machine_that_sleeps_within_15_minutes_says_when_and_offers_an_hour() {
    let mut soon = machine("ready");
    soon.sleep_at = Some((NOW + 5 * 60_000 + 1).to_string());
    let row_soon = row(&soon, None, NOW, &clock);
    assert_eq!(row_soon.head, "Fix the login flow · Sleeps in 6 min");
    assert_eq!(row_soon.lines, ["Nothing holds it."]);
    assert_eq!(
        (row_soon.tone, row_soon.action),
        (Tone::Soon, Some(Action::KeepAwakeHour))
    );
    soon.sleep_at = Some((NOW + 16 * 60_000).to_string());
    assert_eq!(row(&soon, None, NOW, &clock).tone, Tone::Awake);
}

#[test]
fn an_asleep_machine_says_when_it_slept_and_its_next_run() {
    let mut asleep = machine("sleeping");
    asleep.sleeping_since = Some((NOW - 30 * 60_000).to_string());
    asleep.stop_reason = Some("idle".into());
    asleep.next_run_at = Some((NOW + 60 * 60_000).to_string());
    let slept = row(&asleep, None, NOW, &clock);
    assert_eq!(slept.head, "Fix the login flow · Asleep");
    assert_eq!(
        slept.lines,
        ["Slept at t+-30 when idle. Wakes at t+60 for a scheduled run."]
    );
    assert_eq!(slept.action, Some(Action::Wake));
    // Another stop reason, and a run already past, say less.
    asleep.stop_reason = Some("budget".into());
    asleep.next_run_at = Some((NOW - 1).to_string());
    assert_eq!(row(&asleep, None, NOW, &clock).lines, ["Slept at t+-30."]);
}

#[test]
fn a_machine_on_its_way_has_no_button() {
    let queued = row(&machine("queued"), None, NOW, &clock);
    assert_eq!(
        (queued.head.as_str(), queued.action),
        ("Fix the login flow · Waiting for room", None)
    );
}

#[test]
fn holds_read_a_new_host_list_or_an_old_host_hold() {
    let new = json!({ "holds": [
        { "label": "pnpm e2e", "counted": true },
        { "label": "a browser tab", "counted": false, "why": "off" },
        { "label": "" }
    ]});
    assert_eq!(holds(&new, &clock), ["pnpm e2e"]);
    let agent = json!({ "hold": { "until": NOW + 60 * 60_000, "by": "agent", "reason": "watching CI" } });
    assert_eq!(
        holds(&agent, &clock),
        ["The agent keeps it awake until t+60: watching CI"]
    );
    let person = json!({ "hold": { "until": NOW + 60_000, "by": "person" } });
    assert_eq!(holds(&person, &clock), ["You keep it awake until t+1"]);
    assert!(holds(&json!({ "hold": null }), &clock).is_empty());
}

#[gpui_kit::test]
fn without_the_settings_route_now_still_lists_machines_and_lets_one_sleep(cx: &mut TestAppContext) {
    let server = Server::new(&[
        (
            "GET /v1/cloud/machines",
            200,
            json!({ "machines": [{ "id": "m_1", "title": "Fix the login flow", "state": "ready" }] }),
        ),
        ("POST /v1/cloud/machines/m_1/sleep", 200, json!({})),
    ]);
    let (tab, cx) = open(cx, &server);
    wait_for(&server, &tab, cx, |tab| {
        tab.state == State::NotOffered && tab.now.machines.is_some()
    });
    tab.update(cx, |tab, cx| tab.act("m_1".into(), Action::LetItSleep, cx));
    wait_for(&server, &tab, cx, |tab| tab.now.acting.is_none());
    assert_eq!(server.sent("POST /v1/cloud/machines/m_1/sleep").len(), 1);
    tab.read_with(cx, |tab, _| assert_eq!(tab.problem, None));
}
