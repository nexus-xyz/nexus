//! On this app's own workbench, and on an engine that the test plays, for the answers that need a real agent.

use nexus_protocol_client::transport::Incoming;
use nexus_workbench::event::SessionAgent;
use nexus_workbench::linked::merge::{Kept, MergeOutcome};
use nexus_workbench::reply_stream::ReplyStreaming;
use serde_json::{Value, json};

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::session_logs::tests::{App, live, watched};
use super::*;
use crate::machines::tests::until;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_side_chat_starts_and_closes_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "related-1";
    let app = App::new(id);
    app.serves(ReplyStreaming::Word);
    app.opens();
    let (logs, folder) = (app.logs(), app.folder());
    until("the engine", || logs.client().is_some()).await;
    let call = |name: &'static str, thread: String| async move {
        logs.related_call(name, &json!({"threadId": thread}), folder).await
    };

    let side = call("wb_side_chat", id.into())
        .await
        .expect("the engine did it")
        .expect("a side chat");
    let side: ThreadSummary = serde_json::from_value(side).expect("a summary");
    assert!(side.side_chat);
    assert_eq!(side.source_thread_id.as_deref(), Some(id));
    // The engine's own words, and nothing goes twice.
    let nested = call("wb_side_chat", side.id.clone()).await;
    assert!(
        matches!(&nested, Some(Err(error)) if error.contains("Open one on its session")),
        "{nested:?}"
    );
    assert_eq!(call("wb_side_chat_close", side.id.clone()).await, Some(Ok(json!(true))));
    // The older way says that it is gone.
    assert_eq!(call("wb_side_chat_close", side.id).await, None);
    assert_eq!(call("wb_restart", id.into()).await, None, "none of these calls");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_call_has_its_older_answer() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "related-2";
    let app = App::new(id);
    let mut connections = app.is_served();
    app.opens();
    let mut side = watched(&mut connections, id, 2).await;
    live(&side, id, 2, json!([]));
    until("the engine", || app.logs().client().is_some()).await;
    let refused = |code: &str| json!({"error": {"type": "invalid_request_error", "code": code, "message": "No."}});

    let merge = json!({"kind": "conflict", "branch": "fix", "into": "main", "paths": ["a.rs"]});
    let mut answers = Vec::new();
    for (name, how, answer) in [
        ("wb_subsession_merge", "merge", json!({"ok": {"merge": merge}})),
        (
            "wb_subsession_keep",
            "keep",
            json!({"ok": {"merge": merge, "discarded": ["b"]}}),
        ),
        ("wb_subsession_discard", "discard", json!({"ok": {"discarded": [id]}})),
        ("wb_side_chat_close", "close", json!({"ok": {}})),
        ("wb_send_back", "sendBack", json!({"ok": {}})),
        ("wb_send_back", "sendBack", refused("invalid_request")),
        ("wb_send_back", "sendBack", refused("unknown_call")),
    ] {
        let (logs, folder) = (app.logs().clone(), app.folder().to_owned());
        let asked = tokio::spawn(async move { logs.related_call(name, &json!({"threadId": id}), &folder).await });
        let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
        assert_eq!(
            (&call["call"], &call["args"]["how"]),
            (&json!("finishSession"), &json!(how))
        );
        let mut answer = answer;
        answer["id"] = call["id"].clone();
        side.send(Incoming::Text(answer.to_string()));
        answers.push(asked.await.expect("an end"));
    }
    let value = |at: usize| answers[at].clone().expect("done").expect("an answer");
    let outcome: MergeOutcome = serde_json::from_value(value(0)).expect("a merge");
    assert!(
        matches!(&outcome, MergeOutcome::Conflict { paths, .. } if paths == &["a.rs"]),
        "{outcome:?}"
    );
    let kept: Kept = serde_json::from_value(value(1)).expect("a kept subsession");
    assert_eq!((kept.merge, kept.discarded), (outcome, vec!["b".to_owned()]));
    assert_eq!((value(2), value(3), value(4)), (json!(true), json!(false), Value::Null));
    assert_eq!(answers[5], Some(Err("No.".into())), "the engine's own words");
    assert_eq!(answers[6], None, "an older engine");

    let logs = app.logs().clone();
    let other = ForkSubscription {
        agent: SessionAgent::Codex,
        account: Some("me".into()),
    };
    let forked = tokio::spawn(async move { logs.fork(id, Some(7), Some(&other)).await });
    let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    let start = json!({"kind": "fork", "after": 7, "agent": "codex", "account": "me"});
    assert_eq!(
        (&call["call"], &call["args"]["start"]),
        (&json!("startFromSession"), &start)
    );
    drop(side);
    // It may have started, so it never goes the older way too.
    drop(connections);
    app.logs().close();
    let forked = tokio::time::timeout(std::time::Duration::from_secs(20), forked).await;
    assert_eq!(forked.expect("in time").expect("an end"), Some(Err(UNHEARD.into())));

    // While a message is on its way, an end does not wait for it.
    app.logs().sends(id);
    assert_eq!(
        app.logs()
            .related_call("wb_send_back", &json!({"threadId": id}), app.folder())
            .await,
        None
    );
}
