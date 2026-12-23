//! What the person changes about a session, on this app's own workbench and on an engine that the test plays.

use nexus_protocol_client::transport::Incoming;
use nexus_workbench::event::PermissionMode;
use nexus_workbench::reply_stream::ReplyStreaming;
use serde_json::{Value, json};

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::session_logs::tests::{App, hello_with, live, watched, watched_on};
use super::*;
use crate::machines::tests::until;

fn args(id: &str, changes: Value) -> UpdateArgs {
    let mut args = json!({ "threadId": id });
    let fields = changes.as_object().expect("an object").clone();
    args.as_object_mut().expect("an object").extend(fields);
    serde_json::from_value(args).expect("arguments")
}

/// The call of `changes` and its arguments, without the session and the key.
fn call(changes: Value) -> Option<(&'static str, Value)> {
    let (name, args) = match words(&args("s", changes))? {
        Words::Update(args) => ("updateSession", serde_json::to_value(args)),
        Words::Configure(args) => ("configureSession", serde_json::to_value(args)),
    };
    let mut args = args.expect("JSON");
    let fields = args.as_object_mut().expect("an object");
    assert_eq!(fields.remove("session"), Some(json!("s")));
    fields.remove("idempotencyKey").expect("a key");
    Some((name, args))
}

#[test]
fn a_change_is_one_call_or_goes_the_older_way() {
    let update = |args: Value| Some(("updateSession", args));
    assert_eq!(call(json!({"title": "New"})), update(json!({"title": "New"})));
    assert_eq!(
        call(json!({"pinned": true, "archived": false, "name": "", "continueAtReset": true})),
        update(json!({"pinned": true, "archived": false, "name": "", "continueAtReset": true}))
    );
    assert_eq!(call(json!({"settled": true})), update(json!({"settled": true})));
    let kept = update(json!({"settled": false}));
    assert_eq!(call(json!({"keepListed": true})), kept);
    assert_eq!(call(json!({"keepListed": true, "settled": false})), kept);
    assert_eq!(
        call(json!({"snoozedUntil": 1_798_016_400_000_i64})),
        update(json!({"snoozedUntil": "2026-12-23T09:00:00.000Z"}))
    );
    assert_eq!(
        call(json!({"snoozedUntil": 0})),
        update(json!({"snoozedUntil": "1970-01-01T00:00:00.000Z"}))
    );
    let settings = json!({"model": "", "effort": "high", "fast": true, "permissionMode": "plan"});
    let configured = json!({"model": "", "effort": "high", "fast": true, "mode": "plan"});
    assert_eq!(call(settings), Some(("configureSession", configured)));
    let allowed = json!({"orchestration": true});
    assert_eq!(call(allowed.clone()), Some(("configureSession", allowed)));
    let account = json!({"account": "work"});
    assert_eq!(call(account.clone()), Some(("configureSession", account)));
    for no_words in [
        json!({}),
        // The merge of its pull request may settle it again: the protocol cannot say that.
        json!({"settled": false}),
        json!({"settled": true, "keepListed": true}),
        json!({"title": "New", "model": "opus"}),
    ] {
        assert_eq!(call(no_words.clone()), None, "{no_words}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_persons_changes_go_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "rows-1";
    let app = App::new(id);
    let pin = args(id, json!({"pinned": true}));
    assert_eq!(app.logs().change_session(&pin).await, None, "no engine");
    app.serves(ReplyStreaming::Word);
    app.opens();
    until("the engine", || app.logs().client().is_some()).await;

    let later = chrono::Utc::now().timestamp_millis() + 3_600_000;
    let marks = json!({"title": "New title", "pinned": true, "name": "lookout", "snoozedUntil": later});
    assert_eq!(app.logs().change_session(&args(id, marks)).await, Some(Ok(())));
    let now = app.summary();
    assert_eq!((now.title.as_str(), now.pinned), ("New title", true));
    assert_eq!(now.name.as_deref(), Some("lookout"));
    assert_eq!(now.aside.snoozed_until, Some(later));

    let settle = args(id, json!({"settled": true}));
    assert_eq!(app.logs().change_session(&settle).await, Some(Ok(())));
    assert!(app.summary().aside.settled_at.is_some());
    let back = args(id, json!({"settled": false, "keepListed": true, "snoozedUntil": 0}));
    assert_eq!(app.logs().change_session(&back).await, Some(Ok(())));
    let aside = app.summary().aside;
    assert_eq!(
        (aside.settled_at, aside.snoozed_until, aside.keep_listed),
        (None, None, true)
    );

    let mode = args(id, json!({"permissionMode": "plan"}));
    assert_eq!(app.logs().change_session(&mode).await, Some(Ok(())));
    assert!(!app.logs().is_sending(id));
    assert_eq!(app.summary().permission_mode, PermissionMode::Plan, "its agent took it");
    // Refused: the older way says why.
    let wrong = args(id, json!({"name": "Not a name!"}));
    assert_eq!(app.logs().change_session(&wrong).await, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_older_engine_that_ignores_a_word_does_not_count() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "rows-2";
    let app = App::new(id);
    let mut connections = app.is_served();
    app.opens();
    let mut side = watched(&mut connections, id, 2).await;
    live(&side, id, 2, json!([]));
    until("the engine", || app.logs().client().is_some()).await;

    // It would drop these arguments and say that it did the rest.
    let switch = switch(id);
    assert_eq!(app.logs().call("wb_thread_switch_agent", &switch).await, None);
    let restart = json!({"threadId": id, "restart": true});
    assert_eq!(app.logs().call("wb_stop", &restart).await, None);
    let delete = json!({"threadId": id, "discardUncommitted": true});
    assert_eq!(app.logs().delete_call("wb_thread_delete", &delete).await, None);
    let allow = args(id, json!({"orchestration": true}));
    assert_eq!(app.logs().change_session(&allow).await, None);

    let row = |more: Value| {
        let mut row = json!({
            "id": id, "kind": "code", "title": "T", "state": "running", "busy": false, "openPrompts": 0, "queued": 0,
            "where": {"kind": "local"}, "org": null, "project": null, "agent": "claude", "model": null, "parent": null,
            "archived": false, "createdAt": "2026-12-22T06:30:00Z", "updatedAt": "2026-12-22T06:59:00Z",
        });
        let fields = more.as_object().expect("an object").clone();
        row.as_object_mut().expect("an object").extend(fields);
        row
    };
    let whole = json!({"listing": {"pinned": true, "settled": false}, "mode": "default", "name": ""});
    for (row, did) in [(row(json!({})), None), (row(whole), Some(Ok(())))] {
        let logs = app.logs().clone();
        let pin = args(id, json!({"pinned": true}));
        let changed = tokio::spawn(async move { logs.change_session(&pin).await });
        let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
        assert_eq!(
            (&call["call"], &call["args"]["pinned"]),
            (&json!("updateSession"), &json!(true))
        );
        side.send(Incoming::Text(
            json!({"id": call["id"], "ok": {"row": row}}).to_string(),
        ));
        assert_eq!(changed.await.expect("an end"), did);
    }
}

/// The person's choice of Codex on their own plan, as the model menu sends it.
fn switch(id: &str) -> Value {
    json!({
        "threadId": id, "expectedAgent": "claude", "agent": "codex", "model": null, "effort": "high",
        "via": "subscription", "account": null, "fast": false,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_agent_and_a_delete_go_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let id = "rows-3";
    let app = App::new(id);
    let mut connections = app.is_served();
    app.opens();
    let hello = hello_with(&["sessions", "sessionLifecycle"]);
    let mut side = watched_on(&mut connections, id, 2, hello).await;
    live(&side, id, 2, json!([]));
    until("the engine", || app.logs().client().is_some()).await;

    let refused = |code: &str| json!({"type": "invalid_request_error", "code": code, "message": "No."});
    let logs = app.logs().clone();
    let switched = tokio::spawn(async move { logs.call("wb_thread_switch_agent", &switch(id)).await });
    let mut call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    call["args"]["idempotencyKey"].take();
    let sent = json!({
        "session": id, "agent": "codex", "expectedAgent": "claude", "model": "", "effort": "high",
        "via": "subscription", "account": "", "fast": false, "idempotencyKey": null,
    });
    assert_eq!((&call["call"], &call["args"]), (&json!("configureSession"), &sent));
    let error = refused("invalid_request");
    side.send(Incoming::Text(json!({"id": call["id"], "error": error}).to_string()));
    assert_eq!(switched.await.expect("an end"), None, "the older way says why");

    let logs = app.logs().clone();
    let restart = json!({"threadId": id, "restart": true});
    let restarted = tokio::spawn(async move { logs.call("wb_stop", &restart).await });
    let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    assert_eq!(
        (&call["call"], &call["args"]["restart"]),
        (&json!("stopSession"), &json!(true))
    );
    side.send(Incoming::Text(json!({"id": call["id"], "ok": {}}).to_string()));
    assert_eq!(restarted.await.expect("an end"), Some(Ok(())));

    let ask = "Discard uncommitted changes to delete this worktree.";
    let kept = json!({"left": "Its folder is still there."});
    for (code, offer, answer) in [
        (Some("confirmation_required"), true, Some(Err(ask.to_owned()))),
        (Some("confirmation_required"), false, None),
        (Some("invalid_request"), true, None),
        (None, false, Some(Ok(kept["left"].clone()))),
    ] {
        let logs = app.logs().clone();
        let args = json!({"threadId": id, "discardUncommitted": !offer, "offerDiscardUncommitted": offer});
        let deleted = tokio::spawn(async move { logs.delete_call("wb_thread_delete", &args).await });
        let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
        assert_eq!(call["call"], "deleteSession");
        let discards = if offer { Value::Null } else { json!(true) };
        assert_eq!(call["args"]["discardUncommitted"], discards);
        let told = match code {
            Some(code) => json!({"id": call["id"], "error": refused(code)}),
            None => json!({"id": call["id"], "ok": kept}),
        };
        side.send(Incoming::Text(told.to_string()));
        assert_eq!(deleted.await.expect("an end"), answer, "{code:?}");
    }
}
