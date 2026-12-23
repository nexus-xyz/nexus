//! On this app's own workbench, and on an engine that the test plays, for the answers that need a real agent.

use nexus_protocol_client::transport::Incoming;
use nexus_workbench::event::{SessionConnection, TaskOutput};
use nexus_workbench::reply_stream::ReplyStreaming;

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::local_commands::UNHEARD;
use super::super::session_logs::tests::{App, live, watched};
use super::*;
use crate::machines::tests::until;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_engine_says_why_it_cannot() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "work-1";
    let app = App::new(id);
    app.serves(ReplyStreaming::Word);
    app.opens();
    let logs = app.logs();
    until("the engine", || logs.client().is_some()).await;
    let args = json!({"threadId": id});
    // The session has a turn under way, and no setup script and no worktree.
    let compact = logs.work_call("wb_compact", &args).await;
    assert!(
        matches!(&compact, Some(Err(error)) if error.contains("Wait for the turn")),
        "{compact:?}"
    );
    assert_eq!(logs.work_call("wb_setup_stop", &args).await, Some(Ok(Value::Null)));
    let removed = logs.remove_worktree(id).await;
    assert!(
        matches!(&removed, Some(Err(error)) if error.contains("no worktree")),
        "{removed:?}"
    );
    let restored = logs.restore_files(id, 2, false).await;
    assert!(
        matches!(&restored, Some(Err(error)) if error.contains("still working")),
        "{restored:?}"
    );
    // The older way says that there is no such session.
    assert_eq!(
        logs.work_call("wb_setup_stop", &json!({"threadId": "none"})).await,
        None
    );
    assert_eq!(logs.work_call("wb_restart", &args).await, None, "none of these calls");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_call_has_its_older_answer() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "work-2";
    let app = App::new(id);
    let mut connections = app.is_served();
    app.opens();
    let mut side = watched(&mut connections, id, 2).await;
    live(&side, id, 2, json!([]));
    until("the engine", || app.logs().client().is_some()).await;
    let refused = |code: &str| json!({"error": {"type": "invalid_request_error", "code": code, "message": "No."}});

    let connection = json!({"generation": "g", "reportedAt": 5, "model": "opus", "attribution": {"access": "plan"}});
    let output = json!({"output": "ok\n", "totalBytes": 9000, "truncated": true});
    let task = json!({"threadId": id, "taskId": "t1"});
    let tool = json!({"threadId": id, "toolUseId": "toolu_1"});
    let compact = json!({"threadId": id, "instructions": "Keep the plan"});
    let only = json!({"threadId": id});
    let mut answers = Vec::new();
    for (name, args, sent, answer) in [
        (
            "wb_task_stop",
            &task,
            json!(["changeTask", {"change": {"kind": "stop", "task": "t1"}}]),
            json!({"ok": {}}),
        ),
        (
            "wb_task_background",
            &tool,
            json!(["changeTask", {"change": {"kind": "background", "toolCall": "toolu_1"}}]),
            json!({"ok": {"backgrounded": true}}),
        ),
        (
            "wb_task_background",
            &tool,
            json!(["changeTask", {"change": {"kind": "background", "toolCall": "toolu_1"}}]),
            json!({"ok": {"backgrounded": false}}),
        ),
        (
            "wb_task_output",
            &task,
            json!(["readTaskOutput", {"task": "t1"}]),
            json!({ "ok": output }),
        ),
        (
            "wb_connection",
            &only,
            json!(["getSessionConnection", {}]),
            json!({"ok": {"connection": connection}}),
        ),
        (
            "wb_compact",
            &compact,
            json!(["compactSession", {"instructions": "Keep the plan"}]),
            json!({"ok": {}}),
        ),
        (
            "wb_move_to_worktree",
            &only,
            json!(["changeSessionWorktree", {"change": "move"}]),
            refused("invalid_request"),
        ),
        (
            "wb_task_output",
            &task,
            json!(["readTaskOutput", {"task": "t1"}]),
            refused("unknown_call"),
        ),
    ] {
        let (logs, args) = (app.logs().clone(), args.clone());
        let asked = tokio::spawn(async move { logs.work_call(name, &args).await });
        let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
        assert_eq!((&call["call"], &call["args"]["session"]), (&sent[0], &json!(id)));
        for (field, value) in sent[1].as_object().expect("arguments") {
            assert_eq!(&call["args"][field], value, "{name}");
        }
        let mut answer = answer;
        answer["id"] = call["id"].clone();
        side.send(Incoming::Text(answer.to_string()));
        answers.push(asked.await.expect("an end"));
    }
    let value = |at: usize| answers[at].clone().expect("done").expect("an answer");
    assert_eq!(value(0), Value::Null);
    assert_eq!(value(1), json!({"backgrounded": true}));
    assert_eq!(value(2), json!({"backgrounded": false}));
    let read: TaskOutput = serde_json::from_value(value(3)).expect("an output");
    assert_eq!((read.total_bytes, read.truncated), (9000, true));
    let read: SessionConnection = serde_json::from_value(value(4)).expect("a connection");
    assert_eq!(
        (read.model.as_deref(), read.attribution.access.as_deref()),
        (Some("opus"), Some("plan"))
    );
    assert_eq!(value(5), Value::Null);
    assert_eq!(answers[6], Some(Err("No.".into())), "the engine's own words");
    assert_eq!(answers[7], None, "an older engine");

    // While a message is on its way, what needs the session's order does not wait for it.
    app.logs().sends(id);
    let compact = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        app.logs().work_call("wb_compact", &only),
    );
    assert_eq!(compact.await.expect("at once"), None);
    app.logs().sent(id);

    let logs = app.logs().clone();
    let restored = tokio::spawn(async move { logs.restore_files(id, 7, true).await });
    let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    assert_eq!(
        (&call["call"], &call["args"]["after"], &call["args"]["dryRun"]),
        (&json!("restoreSessionFiles"), &json!(7), &json!(true))
    );
    drop(side);
    // It may have been done, so it never goes the older way too.
    drop(connections);
    app.logs().close();
    let restored = tokio::time::timeout(std::time::Duration::from_secs(20), restored).await;
    assert_eq!(restored.expect("in time").expect("an end"), Some(Err(UNHEARD.into())));
}
