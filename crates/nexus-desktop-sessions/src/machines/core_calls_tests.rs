use nexus_protocol_client::transport::{Incoming, ServerSide};
use nexus_workbench::event::ThreadStatus;
use serde_json::json;

use super::super::core_log::tests::{connect, greeted_with, live, opened, watched, watching};
use super::super::tests::until;
use super::*;

pub(in super::super) async fn next(side: &mut ServerSide) -> Value {
    serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON")
}

pub(in super::super) fn answer(side: &ServerSide, call: &Value, answer: Value) {
    let mut answer = answer;
    answer["id"] = call["id"].clone();
    side.send(Incoming::Text(answer.to_string()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_the_person_does_goes_to_the_server_that_has_the_session() {
    let machines = opened("calls1");
    let (_client, mut connections) = connect(&machines);
    // Before the server showed the session, the relay is the way.
    assert!(
        machines
            .call_over_core("calls1", "wb_interrupt", &json!({"threadId": "t1"}))
            .is_none()
    );
    assert!(
        !machines
            .send_over_core("calls1", "t1", "m_0", "Early", false)
            .await
            .expect("an answer")
    );
    machines.transcript("calls1", "t1", false);
    let mut side = watched(&mut connections, 2).await;
    live(&side, 2, &json!([]));
    let read = |server: &mut super::super::Server| server.followed["t1"].streams_over_core();
    until("the session", || machines.with_server("calls1", read) == Some(true)).await;

    let send = {
        let machines = machines.clone();
        nexus_task::spawn(async move { machines.send_over_core("calls1", "t1", "m_1", "Go on", false).await })
    };
    let call = next(&mut side).await;
    assert_eq!(call["call"], "sendSessionMessage");
    let args = json!({"session": "cs_1", "text": "Go on", "idempotencyKey": "m_1"});
    assert_eq!(call["args"], args);
    answer(&side, &call, json!({"ok": {"turn": "tu_1", "queued": false}}));
    assert!(send.await.expect("a task").expect("an answer"));

    // Stop, then an answer to a prompt that the server refuses: that one goes to the machine.
    let stop = machines.call("calls1", "wb_interrupt", json!({"threadId": "t1"}));
    let call = next(&mut side).await;
    assert_eq!(
        (&call["call"], &call["args"]["session"]),
        (&json!("interruptSession"), &json!("cs_1"))
    );
    answer(&side, &call, json!({"ok": {}}));
    assert_eq!(stop.await.expect("an answer"), Ok(Value::Null));

    let approve = json!({"threadId": "t1", "requestId": "r_1", "decision": "allowSession", "message": null, "suggestion": null, "answers": null});
    let approved = machines.call("calls1", "wb_approve", approve);
    let call = next(&mut side).await;
    assert_eq!(call["call"], "answerSessionPrompt");
    assert_eq!(
        (&call["args"]["requestId"], &call["args"]["decision"]),
        (&json!("r_1"), &json!("allowSession"))
    );
    let error = json!({"type": "invalid_request_error", "code": "prompt_not_open", "message": "Not open."});
    answer(&side, &call, json!({"error": error}));
    assert_eq!(
        approved.await.expect("an answer"),
        Err(super::super::NOT_HERE.to_owned())
    );

    let back = machines.call("calls1", "wb_rewind_message", json!({"threadId": "t1", "seq": 2}));
    let call = next(&mut side).await;
    assert_eq!(
        (&call["call"], &call["args"]["session"], &call["args"]["to"]),
        (&json!("rewindSession"), &json!("cs_1"), &json!(2))
    );
    answer(&side, &call, json!({"ok": {}}));
    assert_eq!(back.await.expect("an answer"), Ok(Value::Null));

    // The edited message follows by the same way.
    let (events, _) = futures::channel::mpsc::unbounded();
    let runs = crate::runs::Runs::There(crate::runs::Relay::new("calls1".into(), machines.clone(), events));
    let server = async {
        let call = next(&mut side).await;
        assert_eq!(
            (&call["call"], &call["args"]["text"]),
            (&json!("sendSessionMessage"), &json!("Fix it, with a test"))
        );
        answer(&side, &call, json!({"ok": {"turn": "tu_2", "queued": false}}));
    };
    let (again, ()) = futures::join!(runs.send_again("t1", "Fix it, with a test"), server);
    assert_eq!(again, Ok(true));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn answers_to_questions_go_to_a_server_that_reads_them() {
    let machines = opened("calls5");
    let (_client, mut connections) = connect(&machines);
    machines.transcript("calls5", "t1", false);
    let side = greeted_with(&mut connections, &json!(["sessions", "fullWorkspace"])).await;
    let mut side = watching(side, 2).await;
    live(&side, 2, &json!([]));
    let read = |server: &mut super::super::Server| server.followed["t1"].streams_over_core();
    until("the session", || machines.with_server("calls5", read) == Some(true)).await;
    let given = |answers: Value| {
        json!({
            "threadId": "t1", "requestId": "r_1", "decision": "allow", "message": "This\nRust, Go", "suggestion": null,
            "answers": answers,
        })
    };
    let answered = machines.call(
        "calls5",
        "wb_approve",
        given(json!({"Which?": "This", "langs": ["Rust", "Go"]})),
    );
    let call = next(&mut side).await;
    assert_eq!(call["call"], "answerSessionPrompt");
    // The person's own words stay in the log.
    assert_eq!(call["args"]["message"], "This\nRust, Go");
    assert_eq!(
        call["args"]["answers"],
        json!({"Which?": ["This"], "langs": ["Rust", "Go"]})
    );
    answer(&side, &call, json!({"ok": {}}));
    assert_eq!(answered.await.expect("an answer"), Ok(Value::Null));
    // A form the protocol has no words for.
    let other = given(json!({"Which?": {"pick": 1}}));
    assert!(machines.call_over_core("calls5", "wb_approve", &other).is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_only_the_machine_can_do_goes_to_it() {
    let machines = opened("calls2");
    let (_client, mut connections) = connect(&machines);
    machines.transcript("calls2", "t1", false);
    let side = watched(&mut connections, 2).await;
    live(&side, 2, &json!([]));
    let read = |server: &mut super::super::Server| server.followed["t1"].streams_over_core();
    until("the session", || machines.with_server("calls2", read) == Some(true)).await;
    let rule = json!({"threadId": "t1", "requestId": "r_1", "decision": "allow", "suggestion": 0});
    // This server is from before `answers`: it would drop them.
    let answers = json!({"threadId": "t1", "requestId": "r_1", "decision": "allow", "answers": {"Which?": "This"}});
    for args in [rule, answers] {
        assert!(
            machines.call_over_core("calls2", "wb_approve", &args).is_none(),
            "{args}"
        );
    }
    let other = json!({"threadId": "t2"});
    assert!(machines.call_over_core("calls2", "wb_interrupt", &other).is_none());
    // A message for the turn that runs, to a server that does not say what waits.
    let running = json!({
        "id": "t1", "projectId": "p1", "title": "T", "name": "t", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": ThreadStatus::Running, "costUsd": 0.0,
        "nexusSessions": [], "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1,
        "archived": false,
    });
    let running = serde_json::from_value(running).expect("a session");
    machines.with_server("calls2", |server| server.threads.insert("t1".into(), running));
    assert!(
        !machines
            .send_over_core("calls2", "t1", "m_1", "Look here", false)
            .await
            .expect("an answer")
    );
}

/// The machine sleeps, so the server keeps the change, and the window shows it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn how_the_agent_works_changes_while_the_machine_sleeps() {
    let machines = opened("calls3");
    let (_client, mut connections) = connect(&machines);
    let idle = json!({
        "id": "t1", "projectId": "p1", "title": "T", "name": "t", "agent": "claude", "model": "opus",
        "permissionMode": "default", "via": "nexus", "status": ThreadStatus::Idle, "costUsd": 0.0,
        "nexusSessions": [], "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1,
        "archived": false,
    });
    let idle = serde_json::from_value(idle).expect("a session");
    machines.with_server("calls3", |server| server.threads.insert("t1".into(), idle));
    machines.transcript("calls3", "t1", false);
    let mut side = watched(&mut connections, 2).await;
    live(&side, 2, &json!([]));
    let read = |server: &mut super::super::Server| server.followed["t1"].streams_over_core();
    until("the session", || machines.with_server("calls3", read) == Some(true)).await;

    // One call for one thing: a title goes to the machine.
    for args in [
        json!({"threadId": "t1", "title": "New"}),
        json!({"threadId": "t1", "model": "x", "pinned": true}),
    ] {
        assert!(
            machines.call_over_core("calls3", "wb_thread_update", &args).is_none(),
            "{args}"
        );
    }
    let set = UpdateArgs {
        thread_id: "t1".into(),
        model: Some(String::new()),
        effort: Some("high".into()),
        permission_mode: Some("plan".into()),
        ..UpdateArgs::default()
    };
    let changed = machines.call("calls3", "wb_thread_update", json!(set));
    let call = next(&mut side).await;
    assert_eq!(call["call"], "configureSession");
    let mut args = call["args"].clone();
    args.as_object_mut().expect("arguments").remove("idempotencyKey");
    assert_eq!(
        args,
        json!({"session": "cs_1", "model": "", "effort": "high", "mode": "plan"})
    );
    let row = json!({
        "id": "cs_1", "kind": "code", "title": "T", "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
        "where": {"kind": "cloud", "machine": "cm_1"}, "org": "org_1", "project": null, "agent": "claude", "model": null,
        "parent": null, "archived": false, "createdAt": "2026-12-21T06:30:00Z", "updatedAt": "2026-12-21T06:59:00Z",
    });
    answer(&side, &call, json!({"ok": {"row": row}}));
    assert_eq!(changed.await.expect("an answer"), Ok(Value::Null));
    let held = machines.thread("calls3", "t1").expect("a session");
    assert_eq!(
        (held.model.as_deref(), json!(held.effort), json!(held.permission_mode)),
        (None, json!("high"), json!("plan"))
    );
}
