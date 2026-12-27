//! What a watch does beyond the shared scenarios: a slow app, text that goes away, and the list of sessions.

use std::time::Duration;

use nexus_protocol::conformance::{AsyncTarget, Received, Setup};
use nexus_workbench::core_test::Facts;
use serde_json::{Value, json};

use super::conformance_tests::{Host, SCOPE, on_a_still_clock};

/// A running session of Claude Code with a turn under way.
fn session(id: &str) -> Value {
    json!({
        "row": {"id": id, "title": id, "parent": null, "agent": "claude", "createdAt": "2026-12-21T06:30:00Z",
            "updatedAt": "2026-12-21T06:59:00Z"},
        "events": [{"kind": "user", "text": "Go"}, {"kind": "turnStart", "turnId": "tu_1"}],
    })
}

/// A host with `sessions`, and no app yet.
pub(super) async fn made(sessions: &[&str], limits: Value) -> Host {
    let sessions: Vec<Value> = sessions.iter().map(|id| session(id)).collect();
    let setup: Setup = serde_json::from_value(json!({"sessions": sessions, "limits": limits})).expect("a setup");
    let mut host = Host::new("t");
    host.setup(&setup).await;
    host
}

/// A host with `sessions`, and an app that said hello.
pub(super) async fn host(sessions: &[&str], limits: Value) -> Host {
    let mut host = made(sessions, limits).await;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    assert!(frame(&mut host).await["hello"].is_object());
    host
}

pub(super) async fn frame(host: &mut Host) -> Value {
    match host.receive().await {
        Received::Frame(frame) => frame,
        other => panic!("a frame, not {other:?}"),
    }
}

async fn quiet(host: &mut Host) {
    let next = host.receive().await;
    assert!(matches!(next, Received::Quiet), "{next:?}");
}

pub(super) async fn call(host: &mut Host, name: &str, args: Value) -> Value {
    host.send(json!({"id": 1, "call": name, "args": args})).await;
    frame(host).await
}

async fn wait(host: &mut Host, time: Duration) {
    host.advance(u64::try_from(time.as_millis()).expect("a short time"))
        .await;
}

/// Watches `session` from its last event, up to its live state.
async fn watch(host: &mut Host, session: &str) {
    let answer = call(host, "watchSession", json!({"session": session, "after": 2})).await;
    assert_eq!(answer["ok"]["head"], 2, "{answer}");
    assert_eq!(frame(host).await["event"], "sessionLive");
}

fn text(id: usize, text: &str) -> nexus_workbench::event::WbEvent {
    let event = json!({"kind": "text", "id": format!("m_{id}"), "text": text, "parent": null});
    serde_json::from_value(event).expect("an event")
}

/// An app that stops reading fills the connection. It then gets every event once, and the text that streams now whole.
#[test]
fn a_slow_app_misses_no_event() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        watch(&mut host, "a").await;
        let large = "x".repeat(100 << 10);
        for id in 0..60 {
            host.sessions["a"]
                .streams(&format!("m_{id}"), None, "x")
                .expect("streamed");
            host.sessions["a"].does(text(id, &large)).expect("stored");
            host.settle().await;
        }
        host.sessions["a"].streams("m_last", None, "now").expect("streamed");
        host.sessions["a"].streams("m_last", None, "now and").expect("streamed");
        let (mut seqs, mut streams) = (Vec::new(), String::new());
        loop {
            let push = match host.receive().await {
                Received::Frame(push) => push,
                _ if streams == "now and" => break,
                _ => {
                    wait(&mut host, Duration::from_millis(50)).await;
                    continue;
                }
            };
            match push["event"].as_str() {
                Some("sessionEvents") => {
                    let events = push["payload"]["events"].as_array().expect("events");
                    seqs.extend(events.iter().map(|event| event["seq"].as_u64().expect("a seq")));
                }
                Some("sessionDelta") if push["payload"]["delta"]["id"] == "m_last" => {
                    let delta = &push["payload"]["delta"];
                    streams.truncate(delta["offset"].as_u64().unwrap_or(0) as usize);
                    streams += delta["text"].as_str().expect("a text");
                }
                Some("sessionDelta") => {}
                _ => panic!("{push}"),
            }
        }
        assert_eq!(seqs, (3..63).collect::<Vec<_>>());
    });
}

/// The pieces between two pushes go as one, and text that never gets its final event goes away.
#[test]
fn text_goes_at_a_pace_and_can_go_away() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        watch(&mut host, "a").await;
        let pace = Duration::from_millis(50);
        host.sessions["a"].streams("m_1", None, "é").expect("streamed");
        let whole = frame(&mut host).await;
        assert_eq!(
            whole["payload"]["delta"],
            json!({"id": "m_1", "text": "é", "kind": "text"})
        );
        host.sessions["a"].streams("m_1", None, "é b").expect("streamed");
        // Also when the host looks for more right after it sent the first piece.
        quiet(&mut host).await;
        host.sessions["a"].streams("m_1", None, "é b c").expect("streamed");
        wait(&mut host, pace).await;
        let rest = frame(&mut host).await;
        assert_eq!(
            rest["payload"]["delta"],
            json!({"id": "m_1", "text": " b c", "offset": 1, "kind": "text"})
        );

        host.sessions["a"].takes_back("m_1").expect("taken back");
        wait(&mut host, pace).await;
        let gone = frame(&mut host).await;
        assert_eq!(
            gone["payload"]["delta"],
            json!({"id": "m_1", "text": "", "kind": "text"})
        );
        quiet(&mut host).await;
    });
}

/// Another organization's sign-in ends the watch of a session, and takes its row out of the list.
#[test]
fn a_session_that_is_shown_no_more_ends_its_watch() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        watch(&mut host, "a").await;
        host.server.api.workbench().set_scope("gw|org_2");
        let ended = frame(&mut host).await;
        assert_eq!(ended["event"], "subscriptionEnded");
        assert_eq!(ended["payload"]["error"]["code"], "access_revoked");
        host.sessions["a"].does(text(1, "secret")).expect("stored");
        quiet(&mut host).await;
        let again = call(&mut host, "watchSession", json!({"session": "a"})).await;
        assert_eq!(again["error"]["code"], "session_not_found");
    });
}

#[test]
fn a_connection_has_a_limit_of_subscriptions_and_unwatch_makes_room() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({"subscriptions": 1})).await;
        // A refused watch holds no place.
        let refused = call(&mut host, "watchSession", json!({"session": "b"})).await;
        assert_eq!(refused["error"]["code"], "session_not_found");
        let first = call(&mut host, "watchSession", json!({"session": "a", "after": 2})).await;
        assert_eq!(frame(&mut host).await["event"], "sessionLive");
        let over = call(&mut host, "watchSessions", json!({})).await;
        assert_eq!(over["error"]["code"], "subscription_limit");
        assert_eq!(
            call(&mut host, "unwatch", json!({"sub": first["ok"]["sub"]})).await["ok"],
            json!({})
        );
        assert!(call(&mut host, "watchSessions", json!({})).await["ok"].is_object());
    });
}

#[test]
fn the_list_comes_whole_in_pages_and_then_each_changed_row() {
    on_a_still_clock(async {
        let ids: Vec<String> = (0..201).map(|id| format!("s_{id}")).collect();
        let mut host = host(&ids.iter().map(String::as_str).collect::<Vec<_>>(), json!({})).await;
        let answer = call(&mut host, "watchSessions", json!({})).await;
        assert!(answer["ok"]["sub"].is_number(), "{answer}");
        let mut rows = 0;
        for more in [true, false] {
            let page = frame(&mut host).await["payload"].take();
            assert_eq!((&page["reset"], &page["more"]), (&json!(true), &json!(more)));
            rows += page["rows"].as_array().expect("rows").len();
        }
        assert_eq!(rows, 201);

        let asks = json!({"kind": "approval", "requestId": "rq_1", "toolUseId": "tool_1", "tool": "Bash",
            "input": {"command": "ls"}, "description": null, "suggestions": []});
        host.sessions["s_7"]
            .does(serde_json::from_value(asks).expect("an approval"))
            .expect("stored");
        let change = frame(&mut host).await["payload"].take();
        assert_eq!(change["rows"].as_array().map(Vec::len), Some(1), "{change}");
        assert_eq!(change["rows"][0]["id"], "s_7");
        assert_eq!(change["rows"][0]["openPrompts"], 1);
        // An event that changes nothing in the row is not a change of the list.
        host.sessions["s_8"].streams("m_1", None, "a").expect("streamed");
        wait(&mut host, Duration::from_secs(1)).await;
        quiet(&mut host).await;

        host.server.api.workbench().set_scope("gw|org_2");
        let change = frame(&mut host).await["payload"].take();
        assert_eq!(change["removed"].as_array().map(Vec::len), Some(201));
        assert_eq!(change["rows"], json!([]));
    });
}

/// A side chat has no row, so what happens to it is a change of its session's row, also when it is deleted.
#[test]
fn a_list_with_details_follows_a_side_chat() {
    on_a_still_clock(async {
        let mut host = host(&["a", "b"], json!({})).await;
        let Value::Object(summary) = json!({"agent": "claude", "sideChat": true, "sourceThreadId": "a"}) else {
            unreachable!()
        };
        let facts = Facts {
            id: "side".into(),
            title: "side".into(),
            scope: SCOPE.into(),
            summary,
            folder: host.folder().to_path_buf(),
            ..Facts::default()
        };
        let workbench = host.server.api.workbench().clone();
        let side = workbench.play_session(&facts, &[]).expect("a side chat");
        call(&mut host, "watchSessions", json!({"details": true})).await;
        let page = frame(&mut host).await["payload"].take();
        assert_eq!(page["rows"].as_array().map(Vec::len), Some(2), "{page}");

        let turn = json!({"kind": "turnStart", "turnId": "tu_9"});
        side.does(serde_json::from_value(turn).expect("a turn"))
            .expect("stored");
        let change = frame(&mut host).await["payload"].take();
        assert_eq!(change["rows"][0]["id"], "a", "{change}");
        assert_eq!(change["rows"][0]["details"]["sideChats"][0]["status"], "running");

        workbench.delete_thread("side").await.expect("deleted");
        wait(&mut host, Duration::from_secs(1)).await;
        let change = frame(&mut host).await["payload"].take();
        assert_eq!(change["rows"][0]["id"], "a", "{change}");
        assert!(change["rows"][0]["details"].get("sideChats").is_none(), "{change}");
    });
}
