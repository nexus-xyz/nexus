use nexus_protocol_client::transport::ServerSide;
use serde_json::{Value, json};

use super::super::core_calls::tests::{answer, next};
use super::super::core_log::tests::{connect, greeted, live, opened};
use super::super::history::HistoryRead;
use super::super::tests::until;
use super::*;

/// A window opened these sessions too, and Gateway's history has them up to event 2.
fn also_opened(machines: &Machines, machine: &str, threads: &[&str]) {
    machines.with_server(machine, |server| {
        for thread in threads {
            let followed = server.followed.entry((*thread).into()).or_default();
            (followed.history, followed.gateway_last) = (Some(HistoryRead::Kept), 2);
            followed.take_page(Vec::new(), false, false);
        }
    });
}

fn row(id: &str, parent: Option<&str>, details: &Value) -> Value {
    json!({
        "id": id, "kind": "code", "title": "T", "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
        "where": {"kind": "cloud", "machine": "cm_1"}, "org": "org_1", "project": null, "agent": null, "model": null,
        "parent": parent, "archived": false, "createdAt": "2026-12-22T06:30:00Z", "updatedAt": "2026-12-22T06:59:00Z",
        "details": details,
    })
}

fn details(machine: &str, side_chats: &Value) -> Value {
    json!({"machineSession": machine, "status": "idle", "provider": "nexus", "costUsd": 0.0, "sideChats": side_chats})
}

/// The next call, which must watch `session`: the server says that what follows is live.
async fn watches(side: &mut ServerSide, session: &str) {
    let call = next(side).await;
    assert_eq!(call["call"], "watchSession");
    assert_eq!(call["args"], json!({"session": session, "after": 2}));
    answer(side, &call, json!({"ok": {"sub": 1, "head": 2}}));
}

async fn is_quiet(side: &mut ServerSide) {
    let next = tokio::time::timeout(Duration::from_millis(100), side.receive()).await;
    assert!(next.is_err(), "{next:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_subsession_and_a_side_chat_go_over_the_protocol_by_the_names_that_the_server_gives() {
    let machines = opened("names1");
    also_opened(&machines, "names1", &["t2", "t3"]);
    let (client, mut connections) = connect(&machines);
    let mut side = greeted(&mut connections, &["sessions", "nestedSessions"]).await;
    until("the hello", || client.hello().is_some()).await;

    machines.transcript("names1", "t2", false);
    // A window reads often: one question.
    machines.transcript("names1", "t2", false);
    let call = next(&mut side).await;
    assert_eq!(call["call"], "listSessions");
    assert_eq!(call["args"], json!({"within": "cs_1", "details": true}));
    let beside = json!([{"id": "cs_3", "machineSession": "t3", "status": "idle", "updatedAt": "2026-12-22T06:59:00Z"}]);
    let rows = json!([row("cs_1", None, &details("t1", &beside))]);
    answer(&side, &call, json!({"ok": {"rows": rows, "next": "p2"}}));
    let call = next(&mut side).await;
    assert_eq!(call["args"], json!({"within": "cs_1", "details": true, "cursor": "p2"}));
    let rows = json!([row("cs_2", Some("cs_1"), &details("t2", &json!([])))]);
    answer(&side, &call, json!({"ok": {"rows": rows}}));

    let named = |thread: &str| {
        machines
            .with_server("names1", |server| server.name_on_gateway(thread))
            .flatten()
    };
    until("the names", || named("t2").is_some()).await;
    assert_eq!(
        [named("t1"), named("t2"), named("t3"), named("t4")],
        [Some("cs_1".into()), Some("cs_2".into()), Some("cs_3".into()), None]
    );
    machines.transcript("names1", "t2", false);
    watches(&mut side, "cs_2").await;
    live(&side, 2, &json!([]));
    let streams = |server: &mut Server| server.followed["t2"].streams_over_core();
    until("the session", || machines.with_server("names1", streams) == Some(true)).await;

    // What the person does there goes to that session, not to the first one.
    let stop = machines.call("names1", "wb_interrupt", json!({"threadId": "t2"}));
    let call = next(&mut side).await;
    assert_eq!(
        (&call["call"], &call["args"]["session"]),
        (&json!("interruptSession"), &json!("cs_2"))
    );
    answer(&side, &call, json!({"ok": {}}));
    assert_eq!(stop.await.expect("an answer"), Ok(Value::Null));

    // The side chat's name came along, so nothing is asked for it.
    machines.transcript("names1", "t3", false);
    watches(&mut side, "cs_3").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_without_names_is_not_asked_and_one_that_refuses_is_not_asked_at_once_again() {
    let machines = opened("names2");
    also_opened(&machines, "names2", &["t2"]);
    let (client, mut connections) = connect(&machines);
    let mut side = greeted(&mut connections, &["sessions", "relatedSessions"]).await;
    until("the hello", || client.hello().is_some()).await;
    machines.transcript("names2", "t2", false);
    is_quiet(&mut side).await;

    let machines = opened("names3");
    also_opened(&machines, "names3", &["t2"]);
    let (client, mut connections) = connect(&machines);
    let mut side = greeted(&mut connections, &["sessions", "nestedSessions"]).await;
    until("the hello", || client.hello().is_some()).await;
    machines.transcript("names3", "t2", false);
    let call = next(&mut side).await;
    let error = json!({"type": "api_error", "code": "host_offline", "message": "It sleeps."});
    answer(&side, &call, json!({ "error": error }));
    until("the refusal", || {
        machines.with_server("names3", |server| server.names.next.is_some()) == Some(true)
    })
    .await;
    machines.transcript("names3", "t2", false);
    is_quiet(&mut side).await;
}

#[test]
fn a_name_that_is_not_there_yet_is_asked_for_again_later_and_later() {
    let mut names = Names::default();
    let mut now = Instant::now();
    let mut waits = Vec::new();
    for _ in 0..7 {
        assert!(names.start("cs_1", now));
        assert!(!names.start("cs_1", now), "one question at a time");
        assert!(!names.told("t2", HashMap::new(), now));
        let next = names.next.expect("a wait");
        waits.push((next - now).as_secs());
        assert!(!names.start("cs_1", now));
        now = next;
    }
    assert_eq!(waits, [2, 4, 8, 16, 32, 60, 60]);
    assert!(names.start("cs_1", now));
    let known = HashMap::from([("t2".to_owned(), "cs_2".to_owned())]);
    assert!(names.told("t2", known, now));
    assert!(names.next.is_none(), "another new session is asked for at once");

    // The machine has another session on Gateway now: its names are other ones.
    assert!(names.start("cs_9", now));
    assert!(names.known.is_empty());
}
