use nexus_protocol_client::transport::{Incoming, ServerSide};
use serde_json::json;

use super::super::core_log::tests::{connect, greeted, opened};
use super::super::tests::until;
use super::*;

const NOW: &[&str] = &["sessions", "terminals", "sharedCommands", "commandHistory"];

async fn answers(side: &mut ServerSide, call: &str, answer: Value) -> Value {
    let asked: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    assert_eq!(asked["call"], call);
    let mut answer = json!({ "ok": answer });
    answer["id"] = asked["id"].clone();
    side.send(Incoming::Text(answer.to_string()));
    asked["args"].clone()
}

fn command() -> Value {
    json!({
        "id": "cmd_1", "kind": "command", "title": "make", "state": "running", "cols": 80, "rows": 24,
        "driver": "agent", "head": 0, "createdAt": "2026-12-22T07:00:00Z",
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cloud_sessions_commands_go_to_gateway_under_its_own_id() {
    let machines = opened("commands1");
    let (client, mut connections) = connect(&machines);
    let mut side = greeted(&mut connections, NOW).await;
    until("Gateway", || client.hello().is_some()).await;

    let (there, session, shells) = machines
        .commands_of("commands1", "t1", "list", &json!({}), true)
        .expect("Gateway");
    let (list, asked) = tokio::join!(
        shells.call(Some(there), &session, "list", &Value::Null),
        answers(&mut side, "listTerminals", json!({"terminals": [command()]})),
    );
    assert_eq!(asked["session"], "cs_1");
    assert_eq!(list.expect("over the protocol").expect("a list")[0]["id"], "cmd_1");

    // Another session of the machine has no name on Gateway.
    let other = machines.commands_of("commands1", "t2", "list", &json!({}), true);
    assert!(other.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_relay_keeps_what_gateway_does_not_do() {
    let machines = opened("commands2");
    let (client, mut connections) = connect(&machines);
    let _side = greeted(&mut connections, NOW).await;
    until("Gateway", || client.hello().is_some()).await;
    let goes =
        |op: &str, args: Value, connected| machines.commands_of("commands2", "t1", op, &args, connected).is_some();

    assert!(goes("execute", json!({"id": "cmd_1"}), true));
    assert!(!goes("execute", json!({"id": "cmd_1", "private": true}), true));
    assert!(goes("request_user", json!({"command": "make"}), true));
    assert!(!goes(
        "request_user",
        json!({"command": "make", "review_of": "cmd_1"}),
        true
    ));
    for op in ["restore", "move", "share", "unhide"] {
        assert!(!goes(op, json!({"id": "cmd_1"}), true), "{op}");
    }
    // The person's act wakes a machine that sleeps, and only the relay does that.
    assert!(!goes("execute", json!({"id": "cmd_1"}), false));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gateway_without_the_list_gets_no_part_of_the_pane() {
    let machines = opened("commands3");
    let (client, mut connections) = connect(&machines);
    let _side = greeted(&mut connections, &["sessions", "terminals", "sharedCommands"]).await;
    until("Gateway", || client.hello().is_some()).await;
    let args = json!({"id": "cmd_1"});
    assert!(machines.commands_of("commands3", "t1", "stop", &args, true).is_none());
}
