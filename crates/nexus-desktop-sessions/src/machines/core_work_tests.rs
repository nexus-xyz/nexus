use nexus_protocol_client::transport::{MemoryServer, ServerSide};
use serde_json::json;

use super::super::core_calls::tests::{answer, next};
use super::super::core_log::tests::{connect, live, opened, watched_with};
use super::super::tests::until;
use super::*;

/// Session `t1` as it comes from a server with these features.
async fn followed(machines: &Machines, machine: &str, connections: &mut MemoryServer, features: &[&str]) -> ServerSide {
    machines.transcript(machine, "t1", false);
    let side = watched_with(connections, 2, features).await;
    live(&side, 2, &json!([]));
    let read = |server: &mut super::super::Server| server.followed["t1"].streams_over_core();
    until("the session", || machines.with_server(machine, read) == Some(true)).await;
    side
}

fn not_here() -> Result<Value, String> {
    Err(super::super::NOT_HERE.to_owned())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_agents_work_goes_to_the_server_that_offers_it() {
    let machines = opened("work1");
    let (_client, mut connections) = connect(&machines);
    let mut side = followed(&machines, "work1", &mut connections, &["sessions", "agentWork"]).await;
    let connection = json!({"generation": "g", "reportedAt": 5, "model": "opus", "attribution": {"access": "plan"}});
    let output = json!({"output": "ok\n", "totalBytes": 9000, "truncated": true});
    for (name, args, call, sent, ok, older) in [
        (
            "wb_task_stop",
            json!({"taskId": "k1"}),
            "changeTask",
            json!({"change": {"kind": "stop", "task": "k1"}}),
            json!({}),
            Value::Null,
        ),
        (
            "wb_task_background",
            json!({"toolUseId": "toolu_1"}),
            "changeTask",
            json!({"change": {"kind": "background", "toolCall": "toolu_1"}}),
            json!({"backgrounded": false}),
            json!({"backgrounded": false}),
        ),
        (
            "wb_task_output",
            json!({"taskId": "k1"}),
            "readTaskOutput",
            json!({"task": "k1"}),
            output.clone(),
            output,
        ),
        (
            "wb_compact",
            json!({"instructions": "Keep the plan"}),
            "compactSession",
            json!({"instructions": "Keep the plan"}),
            json!({}),
            Value::Null,
        ),
        (
            "wb_setup_stop",
            json!({}),
            "stopSessionSetup",
            json!({}),
            json!({}),
            Value::Null,
        ),
    ] {
        let mut args = args;
        args["threadId"] = json!("t1");
        let asked = machines.call("work1", name, args);
        let got = next(&mut side).await;
        assert_eq!((&got["call"], &got["args"]["session"]), (&json!(call), &json!("cs_1")));
        for (field, value) in sent.as_object().expect("arguments") {
            assert_eq!(&got["args"][field], value, "{name}");
        }
        answer(&side, &got, json!({ "ok": ok }));
        assert_eq!(asked.await.expect("an answer"), Ok(older), "{name}");
    }
    let asked = machines.call("work1", "wb_connection", json!({"threadId": "t1"}));
    let got = next(&mut side).await;
    assert_eq!(got["call"], "getSessionConnection");
    answer(&side, &got, json!({"ok": {"connection": connection}}));
    assert_eq!(asked.await.expect("an answer").expect("a connection")["model"], "opus");

    // Another session of the machine has no name on the server.
    let other = machines.call("work1", "wb_compact", json!({"threadId": "t2"}));
    assert_eq!(other.await.expect("an answer"), not_here());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refusal_is_shown_and_a_server_that_cannot_leaves_it_to_the_machine() {
    let machines = opened("work2");
    let (_client, mut connections) = connect(&machines);
    let mut side = followed(&machines, "work2", &mut connections, &["sessions", "agentWork"]).await;
    let words = "Wait for the turn to end.".to_owned();
    for (code, expected) in [
        ("invalid_request", Err(words.clone())),
        ("host_offline", not_here()),
        ("unknown_call", not_here()),
    ] {
        let asked = machines.call("work2", "wb_compact", json!({"threadId": "t1"}));
        let got = next(&mut side).await;
        let error = json!({"type": "invalid_request_error", "code": code, "message": words});
        answer(&side, &got, json!({ "error": error }));
        assert_eq!(asked.await.expect("an answer"), expected, "{code}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_without_the_agents_work_is_not_asked() {
    let machines = opened("work3");
    let (_client, mut connections) = connect(&machines);
    let _side = followed(&machines, "work3", &mut connections, &["sessions", "fullWorkspace"]).await;
    for call in CALLS {
        let args = json!({"threadId": "t1", "taskId": "k1", "toolUseId": "toolu_1"});
        assert!(machines.work_over_core("work3", call, &args).is_none(), "{call}");
    }
}
