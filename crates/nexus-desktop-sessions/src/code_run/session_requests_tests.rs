//! On an engine that the test plays: what goes to it, and what each of its answers means here.

use nexus_protocol_client::transport::{Incoming, ServerSide};
use nexus_workbench::reply_stream::ReplyStreaming;
use serde_json::{Value, json};

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::local_commands::UNHEARD;
use super::super::session_logs::tests::{App, live, watched};
use super::*;
use crate::machines::tests::until;

/// The older `call`, `older` with the session in it, as the engine gets it, and what the caller hears after `answer`.
async fn asked(
    app: &App,
    side: &mut ServerSide,
    id: &str,
    (name, older): (&'static str, Value),
    mut answer: Value,
) -> (Value, Option<Result<(), String>>) {
    let logs = app.logs().clone();
    let mut args = older;
    args["threadId"] = id.into();
    let asked = tokio::spawn(async move { logs.request_call(name, &args).await });
    let mut call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    answer["id"] = call["id"].take();
    side.send(Incoming::Text(answer.to_string()));
    let sent = call["args"].as_object_mut().expect("arguments");
    assert_eq!(sent.remove("session"), Some(json!(id)));
    assert!(sent.remove("idempotencyKey").is_some());
    (json!([call["call"], call["args"]]), asked.await.expect("an end"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_older_call_has_its_words() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "requests-1";
    let app = App::new(id);
    let mut connections = app.is_served();
    app.opens();
    let mut side = watched(&mut connections, id, 2).await;
    live(&side, id, 2, json!([]));
    until("the engine", || app.logs().client().is_some()).await;

    let start = |mut args: Value| {
        args["requestId"] = "r".into();
        ("wb_session_start_answer", args)
    };
    let answered = |answer: Value| json!(["answerSessionRequest", {"request": "r", "answer": answer}]);
    for (older, sent) in [
        (
            start(json!({"choice": "new", "remember": false})),
            answered(json!({"kind": "new"})),
        ),
        (
            start(json!({"choice": "new", "remember": false, "location": "local"})),
            answered(json!({"kind": "new", "place": "computer"})),
        ),
        (
            start(json!({"choice": "new", "remember": true, "location": "cloud", "place": "agent"})),
            answered(json!({"kind": "new", "place": "cloud", "remember": true, "later": "agent"})),
        ),
        (
            start(json!({"choice": "here", "remember": true})),
            answered(json!({"kind": "here", "remember": true})),
        ),
        (
            ("wb_session_start_dismiss", json!({"requestId": "r"})),
            answered(json!({"kind": "dismiss"})),
        ),
        (
            ("wb_app_action_answer", json!({"requestId": "r", "approve": true})),
            answered(json!({"kind": "approve"})),
        ),
        (
            ("wb_app_action_answer", json!({"requestId": "r", "approve": false})),
            answered(json!({"kind": "decline"})),
        ),
        (
            ("wb_app_action_undo", json!({"token": "u_1"})),
            json!(["undoSessionAction", {"run": "u_1"}]),
        ),
    ] {
        let done = asked(&app, &mut side, id, older, json!({"ok": {}})).await;
        assert_eq!(done, (sent, Some(Ok(()))));
    }

    let undo = || ("wb_app_action_undo", json!({"token": "u_1"}));
    for (code, heard) in [
        ("prompt_not_open", Some(Err("No.".into()))),
        ("invalid_request", Some(Err("No.".into()))),
        // An older engine, or a session that is elsewhere: the older way asks.
        ("unknown_call", None),
        ("session_not_found", None),
    ] {
        let error = json!({"error": {"type": "invalid_request_error", "code": code, "message": "No."}});
        assert_eq!(asked(&app, &mut side, id, undo(), error).await.1, heard, "{code}");
    }

    // The protocol has no word for these, so the older way asks. Nothing went to the engine.
    let logs = app.logs();
    for (name, args) in [
        start(json!({"choice": "ask"})),
        start(json!({"choice": "new", "location": "auto"})),
        ("wb_restart", json!({})),
    ] {
        let mut args = args;
        args["threadId"] = id.into();
        assert_eq!(logs.request_call(name, &args).await, None, "{name}");
    }

    // The engine leaves with an answer on its way: it may have counted, so it never goes twice.
    let gone = logs.clone();
    let args = json!({"threadId": id, "requestId": "r", "approve": true});
    let approved = tokio::spawn(async move { gone.request_call("wb_app_action_answer", &args).await });
    side.receive().await.expect("a call");
    drop(side);
    drop(connections);
    logs.close();
    let approved = tokio::time::timeout(std::time::Duration::from_secs(20), approved).await;
    assert_eq!(approved.expect("in time").expect("an end"), Some(Err(UNHEARD.into())));
}
