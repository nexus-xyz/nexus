//! The optional facts of a session's row that no shared scenario plays here, and the commands that change them.

use nexus_protocol::conformance::{AsyncTarget, Setup};
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame};

/// A host with session `a` at rest, whose row also says `facts`, and an app that said hello.
pub(super) async fn at_rest(facts: Value) -> Host {
    let mut row = json!({"id": "a", "title": "Fix the login", "agent": "claude", "createdAt": "2026-12-20T06:30:00Z",
        "updatedAt": "2026-12-20T06:59:00Z", "actedAt": "2026-12-20T06:40:00Z", "attentionAt": "2026-12-20T06:58:00Z"});
    for (field, value) in facts.as_object().expect("an object") {
        row[field] = value.clone();
    }
    let setup: Setup = serde_json::from_value(json!({"sessions": [{"row": row, "events": []}]})).expect("a setup");
    let mut host = Host::new("t");
    host.setup(&setup).await;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    assert!(frame(&mut host).await["hello"].is_object());
    host
}

pub(super) async fn command(host: &mut Host, name: &str, key: &str, mut args: Value) -> Value {
    args["session"] = "a".into();
    args["idempotencyKey"] = key.into();
    call(host, name, args).await
}

async fn row(host: &mut Host) -> Value {
    call(host, "getSession", json!({"session": "a"})).await["ok"]["row"].clone()
}

async fn does(host: &mut Host, event: Value) {
    host.settle().await;
    let event = serde_json::from_value(event).expect("an event");
    host.sessions["a"].does(event).expect("stored");
}

fn approval() -> Value {
    json!({"kind": "approval", "requestId": "rq", "toolUseId": "tool", "tool": "Bash",
        "input": {"command": "npm test"}, "description": "Run npm test", "suggestions": []})
}

fn turn_end(turn: &Value) -> Value {
    json!({"kind": "turnEnd", "turnId": turn, "status": "completed", "costUsd": 0.0, "durationMs": 1, "error": null})
}

/// A person's message moves `actedAt`, and what the agent does moves `attentionAt`. Neither moves the other.
#[test]
fn a_message_and_the_agent_each_move_their_own_time() {
    on_a_still_clock(async {
        let mut host = at_rest(json!({})).await;
        let start = row(&mut host).await;
        let sent = command(&mut host, "sendSessionMessage", "k-1", json!({"text": "Run the tests"})).await;
        let after_message = row(&mut host).await;
        assert_ne!(after_message["actedAt"], start["actedAt"], "{after_message}");
        assert_eq!(after_message["attentionAt"], start["attentionAt"]);

        does(&mut host, approval()).await;
        let after_prompt = row(&mut host).await;
        assert_eq!(after_prompt["actedAt"], after_message["actedAt"]);
        assert_ne!(after_prompt["attentionAt"], start["attentionAt"], "{after_prompt}");

        let answer = json!({"requestId": "rq", "decision": "allow"});
        command(&mut host, "answerSessionPrompt", "k-2", answer).await;
        does(&mut host, turn_end(&sent["ok"]["turn"])).await;
        let after_turn = row(&mut host).await;
        assert_eq!(after_turn["actedAt"], after_message["actedAt"]);
        assert_eq!(after_turn["busy"], false);
    });
}

#[test]
fn a_pin_a_snooze_and_a_settle_change_alone() {
    on_a_still_clock(async {
        let mut host = at_rest(json!({})).await;
        let start = row(&mut host).await;
        assert_eq!(start["listing"], json!({"pinned": false, "settled": false}));

        command(&mut host, "updateSession", "k-1", json!({"pinned": true})).await;
        let until = "2999-01-05T09:00:00Z";
        let snoozed = command(&mut host, "updateSession", "k-2", json!({"snoozedUntil": until})).await;
        let listing = json!({"pinned": true, "settled": false, "snoozedUntil": until});
        assert_eq!(snoozed["ok"]["row"]["listing"], listing, "{snoozed}");
        assert_eq!(snoozed["ok"]["row"]["updatedAt"], start["updatedAt"]);

        let refused = command(&mut host, "updateSession", "k-3", json!({"snoozedUntil": "tomorrow"})).await;
        assert_eq!(refused["error"]["code"], "invalid_request");
        assert_eq!(refused["error"]["param"], "snoozedUntil");

        // A prompt wakes it.
        let sent = command(&mut host, "sendSessionMessage", "k-4", json!({"text": "Run the tests"})).await;
        assert_eq!(row(&mut host).await["listing"], listing);
        does(&mut host, approval()).await;
        assert_eq!(
            row(&mut host).await["listing"],
            json!({"pinned": true, "settled": false})
        );

        // A settle lets the turn go on.
        let settled = command(&mut host, "updateSession", "k-5", json!({"settled": true})).await;
        assert_eq!(settled["ok"]["row"]["listing"]["settled"], true, "{settled}");
        assert_eq!(settled["ok"]["row"]["busy"], true);
        let back = command(&mut host, "updateSession", "k-6", json!({"settled": false})).await;
        assert_eq!(back["ok"]["row"]["listing"]["settled"], false, "{back}");
        does(&mut host, turn_end(&sent["ok"]["turn"])).await;

        // A merge does not settle it again after the person brought it back.
        let summary = host.server.api.workbench().threads().expect("sessions").remove(0);
        assert!(!nexus_workbench::snooze::settles(&summary, 7));
    });
}

#[test]
fn a_time_in_the_past_wakes_a_session() {
    on_a_still_clock(async {
        let mut host = at_rest(json!({})).await;
        command(
            &mut host,
            "updateSession",
            "k-1",
            json!({"snoozedUntil": "2999-01-05T09:00:00Z"}),
        )
        .await;
        let awake = command(
            &mut host,
            "updateSession",
            "k-2",
            json!({"snoozedUntil": "2020-01-01T00:00:00Z"}),
        )
        .await;
        assert_eq!(
            awake["ok"]["row"]["listing"],
            json!({"pinned": false, "settled": false}),
            "{awake}"
        );
    });
}

#[test]
fn only_a_limit_with_a_reset_time_can_go_on_by_itself() {
    on_a_still_clock(async {
        let limited = |scheduled: bool| json!({"resetsAt": "2999-01-01T00:00:00Z", "scheduled": scheduled});
        let mut host = at_rest(json!({"limited": limited(true)})).await;
        assert_eq!(row(&mut host).await["limited"], limited(true));
        for (key, on) in [("k-1", false), ("k-2", true)] {
            let changed = command(&mut host, "updateSession", key, json!({"continueAtReset": on})).await;
            assert_eq!(changed["ok"]["row"]["limited"], limited(on), "{changed}");
        }
        command(
            &mut host,
            "sendSessionMessage",
            "k-3",
            json!({"text": "Go on with my own key"}),
        )
        .await;
        assert_eq!(row(&mut host).await["limited"], Value::Null);
        let refused = command(&mut host, "updateSession", "k-4", json!({"continueAtReset": true})).await;
        assert_eq!(refused["error"]["param"], "continueAtReset", "{refused}");
    });
}
