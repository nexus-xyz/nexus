use std::sync::{Arc, Mutex};

use serde_json::json;

use super::*;
use crate::project_memory::fakes::{FakeCache, FakeGateway, SharedCache, delete, error, note, ok, upsert};

fn memory() -> (ProjectMemory, Arc<FakeGateway>, SharedCache) {
    let gateway = Arc::new(FakeGateway::default());
    let cache: SharedCache = Arc::new(Mutex::new(FakeCache::default()));
    let memory = ProjectMemory::new(
        "prj_1",
        Box::new(gateway.clone()),
        Box::new(cache.clone()),
        Operations::in_memory().expect("open"),
    );
    (memory, gateway, cache)
}

fn on(generation: u64) -> Sent {
    ok(
        json!({ "projectId": "prj_1", "enabled": true, "generation": generation, "version": 1,
               "access": { "read": true, "write": true }, "caller": "session" }),
    )
}

fn snapshot(notes: Value) -> Sent {
    ok(json!({ "notes": notes, "cursor": "c1", "nextPageToken": null, "generation": 1 }))
}

fn changes(changes: Value, cursor: &str) -> Sent {
    ok(json!({ "changes": changes, "cursor": cursor, "hasMore": false, "generation": 1 }))
}

fn text(handled: &Handled) -> Value {
    let Handled::Answer(answer) = handled else {
        panic!("an answer, not {handled:?}");
    };
    serde_json::from_str(answer["content"][0]["text"].as_str().expect("text")).expect("json")
}

fn ids(answer: &Value) -> Vec<&str> {
    answer["notes"]
        .as_array()
        .expect("notes")
        .iter()
        .filter_map(|note| note["id"].as_str())
        .collect()
}

use super::super::ports::Sent;

#[tokio::test]
async fn a_delete_from_another_device_reaches_an_open_session_at_its_next_recall() {
    let (memory, gateway, _) = memory();
    FakeGateway::script(&gateway.state, [on(1)]);
    FakeGateway::script(
        &gateway.snapshot,
        [snapshot(json!([
            note("note_aaaa", 1, "A", "a"),
            note("note_bbbb", 1, "B", "b")
        ]))],
    );
    FakeGateway::script(
        &gateway.changes,
        [
            changes(json!([]), "c1"),
            // Another device deleted a note and edited the other.
            changes(
                json!([delete("note_aaaa", 2), upsert(note("note_bbbb", 2, "B", "b2"))]),
                "c2",
            ),
        ],
    );
    let first = text(&memory.call("t1", "recall", &json!({}), 0).await);
    assert_eq!(ids(&first), ["note_aaaa", "note_bbbb"]);
    assert_eq!(first["scope"], "project");
    let second = text(&memory.call("t1", "recall", &json!({}), 0).await);
    assert_eq!(ids(&second), ["note_bbbb"]);
    assert_eq!(second["notes"][0]["revision"], 2);
    // The state route was asked once: synced stays known.
    assert_eq!(gateway.called("state"), 1);
}

#[tokio::test]
async fn a_project_without_synced_memory_keeps_todays_path_and_no_answer_never_takes_it() {
    for (answer, expected) in [
        (error(405, "method_not_allowed"), Some(Handled::Legacy)),
        (error(404, "not_found"), Some(Handled::Legacy)),
        (
            ok(json!({ "projectId": "prj_1", "enabled": false })),
            Some(Handled::Legacy),
        ),
        // A proxy's bare 404, a success that does not read, or no answer at all, settles nothing.
        (ok(json!({ "projectId": "prj_1" })), None),
        (ok(json!({ "enabled": true, "access": {} , "generation": 1 })), None),
        (
            Ok(crate::project_memory::ports::Reply {
                status: 404,
                code: None,
                body: Value::Null,
                replayed: false,
            }),
            None,
        ),
        (Err("timed out".into()), None),
    ] {
        let (memory, gateway, _) = memory();
        FakeGateway::script(&gateway.state, [answer]);
        let handled = memory.call("t1", "remember", &json!({ "text": "x" }), 0).await;
        match expected {
            Some(expected) => assert_eq!(handled, expected),
            None => {
                let answer = text(&handled);
                assert_eq!(
                    (answer["message"].as_str(), answer["retryable"].as_bool()),
                    (Some(answers::UNREACHABLE), Some(true))
                );
            }
        }
        assert_eq!(gateway.called("write"), 0);
    }
}

#[tokio::test]
async fn an_edit_names_the_version_its_recall_gave_and_a_newer_change_is_refused_not_overwritten() {
    let (memory, gateway, _) = memory();
    FakeGateway::script(&gateway.state, [on(1)]);
    FakeGateway::script(&gateway.snapshot, [snapshot(json!([note("note_aaaa", 1, "A", "a")]))]);
    // Another device edits the note after this session's recall.
    let edited = changes(json!([upsert(note("note_aaaa", 2, "A", "theirs"))]), "c2");
    FakeGateway::script(
        &gateway.changes,
        [changes(json!([]), "c1"), edited]
            .into_iter()
            .chain((0..4).map(|_| changes(json!([]), "c2"))),
    );
    let read = text(&memory.call("t1", "recall", &json!({}), 0).await);
    let version = read["notes"][0]["version"].as_str().expect("a version").to_string();
    assert_eq!(version, "1.1.");

    let edit = |extra: Value| {
        let operation = uuid::Uuid::now_v7().to_string();
        let now = uuid::Uuid::parse_str(&operation)
            .ok()
            .and_then(|id| id.get_timestamp())
            .map_or(0, |stamp| stamp.to_unix().0);
        let mut arguments = json!({ "id": "note_aaaa", "text": "mine", "operationId": operation });
        if let (Some(arguments), Value::Object(extra)) = (arguments.as_object_mut(), extra) {
            arguments.extend(extra);
        }
        (arguments, now)
    };
    // No version: refused here, before anything is sent, even though the cache knows revision 2.
    let (tokenless, now) = edit(json!({}));
    let refused = text(&memory.call("t1", "edit", &tokenless, now).await);
    assert_eq!(refused["message"], crate::project_memory::request::NO_VERSION);
    assert_eq!(gateway.called("write"), 0);

    // The version recall gave: sent with If-Match 1, never the cache's 2, and Gateway's refusal is the answer.
    FakeGateway::script(
        &gateway.write,
        [crate::project_memory::fakes::refused(
            412,
            "version_mismatch",
            json!({ "revision": 2 }),
        )],
    );
    let (stale, now) = edit(json!({ "version": version }));
    let answer = text(&memory.call("t1", "edit", &stale, now).await);
    assert_eq!(answer["message"], answers::CHANGED);
    let writes = gateway.writes.lock().expect("writes").clone();
    assert_eq!(writes.iter().map(|write| write.if_match).collect::<Vec<_>>(), [Some(1)]);
}

#[tokio::test]
async fn a_cache_that_did_not_open_keeps_a_synced_project_off_todays_path() {
    for (state, legacy) in [
        (on(1), false),
        (ok(json!({ "projectId": "prj_1", "enabled": false })), true),
    ] {
        let gateway = Arc::new(FakeGateway::default());
        let memory = ProjectMemory::new(
            "prj_1",
            Box::new(gateway.clone()),
            Box::new(Unavailable),
            Operations::in_memory().expect("open"),
        );
        FakeGateway::script(&gateway.state, [state]);
        let handled = memory.call("t1", "remember", &json!({ "text": "x" }), 0).await;
        if legacy {
            assert_eq!(handled, Handled::Legacy);
        } else {
            assert_eq!(text(&handled)["retryable"], true);
        }
        assert_eq!(gateway.called("write"), 0);
    }
}

#[tokio::test(start_paused = true)]
async fn a_call_out_of_time_answers_without_waiting_for_another_call() {
    let (memory, _, _) = memory();
    let busy = memory.held.lock().await;
    let operation = uuid::Uuid::now_v7().to_string();
    let answer = text(
        &memory
            .call("t1", "remember", &json!({ "text": "x", "operationId": operation }), 0)
            .await,
    );
    assert_eq!(
        (answer["operationId"].as_str(), answer["retryable"].as_bool()),
        (Some(operation.as_str()), Some(true))
    );
    let recall = text(&memory.call("t1", "recall", &json!({}), 0).await);
    assert_eq!(recall["message"], answers::UNREACHABLE);
    drop(busy);
}

#[tokio::test]
async fn lost_access_takes_the_notes_off_the_machine_and_is_never_todays_path() {
    let (memory, gateway, cache) = memory();
    FakeGateway::script(&gateway.state, [on(1)]);
    FakeGateway::script(
        &gateway.snapshot,
        [snapshot(json!([note("note_aaaa", 1, "A", "secret")]))],
    );
    FakeGateway::script(
        &gateway.changes,
        [changes(json!([]), "c1"), error(403, "memory_read_forbidden")],
    );
    text(&memory.call("t1", "recall", &json!({}), 0).await);
    assert_eq!(cache.lock().expect("cache").texts(), ["secret"]);

    let denied = text(&memory.call("t1", "recall", &json!({}), 0).await);
    assert_eq!(denied["message"], answers::DENIED);
    assert!(cache.lock().expect("cache").texts().is_empty());
    // Until the state route is asked again, the session is refused without a call.
    let again = text(&memory.call("t1", "remember", &json!({ "text": "x" }), 0).await);
    assert_eq!(again["message"], answers::DENIED);
    assert_eq!(gateway.called("write"), 0);
}

#[tokio::test]
async fn a_write_sent_to_gateway_is_never_sent_on_todays_path_after_memory_goes_off() {
    let (memory, gateway, _) = memory();
    let operation = uuid::Uuid::now_v7().to_string();
    let arguments = json!({ "text": "x", "operationId": operation });
    let now = uuid::Uuid::parse_str(&operation)
        .ok()
        .and_then(|id| id.get_timestamp())
        .map_or(0, |stamp| stamp.to_unix().0);
    // The state route is asked once, then again before each write once memory is off.
    let off = || ok(json!({ "projectId": "prj_1", "enabled": false }));
    FakeGateway::script(&gateway.state, [on(1), off(), off(), off(), off()]);
    FakeGateway::script(&gateway.snapshot, [snapshot(json!([]))]);
    FakeGateway::script(
        &gateway.changes,
        [changes(json!([]), "c1"), error(409, "project_memory_off")],
    );
    // The write's answer is lost.
    FakeGateway::script(&gateway.write, [Err("connection reset".into())]);
    let first = text(&memory.call("t1", "remember", &arguments, now).await);
    assert_eq!(first["operationId"], operation.as_str());

    // The retry finds memory off: it is answered here, not queued for the app.
    let retry = memory.call("t1", "remember", &arguments, now).await;
    assert_eq!(text(&retry)["message"], answers::UNKNOWN_NOW);
    // Another session's retry of it is refused, not sent on today's path either.
    let other = memory.call("t2", "remember", &arguments, now).await;
    assert_eq!(text(&other)["message"], answers::NOT_THIS_SESSION);
    // Nor is another change under its operationId: its text went with the purge, so it can't be compared, and it is
    // answered from the record.
    let mut changed = arguments.clone();
    changed["text"] = json!("other words");
    let changed = memory.call("t1", "remember", &changed, now).await;
    assert_eq!(text(&changed)["message"], answers::UNKNOWN_NOW);
    // A new change takes today's path.
    let new = json!({ "text": "y", "operationId": uuid::Uuid::now_v7().to_string() });
    assert_eq!(memory.call("t1", "remember", &new, now).await, Handled::Legacy);
}

fn operation() -> (Value, u64) {
    let operation = uuid::Uuid::now_v7().to_string();
    let now = uuid::Uuid::parse_str(&operation)
        .ok()
        .and_then(|id| id.get_timestamp())
        .map_or(0, |stamp| stamp.to_unix().0);
    (json!({ "text": "x", "operationId": operation }), now)
}

#[tokio::test]
async fn without_its_records_on_disk_no_write_goes_anywhere_and_an_expired_retry_is_refused() {
    let gateway = Arc::new(FakeGateway::default());
    let memory = ProjectMemory::with(
        "prj_1",
        Box::new(gateway.clone()),
        Box::new(Arc::new(Mutex::new(FakeCache::default()))),
        Operations::in_memory().expect("open"),
        false,
    );
    let (arguments, now) = operation();
    let answer = text(&memory.call("t1", "remember", &arguments, now).await);
    assert_eq!(answer["message"], answers::NOT_RECORDED);
    assert_eq!((gateway.called("state"), gateway.called("write")), (0, 0));

    // On today's path, an operationId older than the records are kept is refused, not taken for a new change.
    let (memory, gateway, _) = self::memory();
    FakeGateway::script(&gateway.state, [ok(json!({ "projectId": "prj_1", "enabled": false }))]);
    let (arguments, now) = operation();
    let later = now + crate::project_memory::request::RETRY_DAYS * 86_400 + 1;
    assert_ne!(memory.call("t1", "remember", &arguments, later).await, Handled::Legacy);
}

#[tokio::test]
async fn todays_path_is_confirmed_by_the_state_route_before_each_write_and_after_a_missing_route() {
    // Memory was off, then turned on: the next write asks again and goes to Gateway.
    let (memory, gateway, _) = memory();
    FakeGateway::script(
        &gateway.state,
        [ok(json!({ "projectId": "prj_1", "enabled": false })), on(1)],
    );
    FakeGateway::script(&gateway.snapshot, [snapshot(json!([]))]);
    FakeGateway::script(&gateway.changes, [changes(json!([]), "c1")]);
    let (first, now) = operation();
    assert_eq!(memory.call("t1", "remember", &first, now).await, Handled::Legacy);
    let (second, now) = operation();
    assert_ne!(memory.call("t1", "remember", &second, now).await, Handled::Legacy);
    assert_eq!((gateway.called("state"), gateway.called("write")), (2, 1));

    // A pull meets a missing route (a proxy's, perhaps): today's path waits for the state route, which says on.
    let (memory, gateway, _) = memory_with_recall().await;
    FakeGateway::script(&gateway.state, [on(1)]);
    let handled = memory.call("t1", "recall", &json!({}), 0).await;
    assert_eq!(text(&handled)["retryable"], true);
    assert_eq!(gateway.called("state"), 2);
}

/// A machine that recalled once, whose next pull meets a missing route.
async fn memory_with_recall() -> (ProjectMemory, Arc<FakeGateway>, SharedCache) {
    let (memory, gateway, cache) = memory();
    FakeGateway::script(&gateway.state, [on(1)]);
    FakeGateway::script(&gateway.snapshot, [snapshot(json!([]))]);
    FakeGateway::script(&gateway.changes, [changes(json!([]), "c1"), error(404, "not_found")]);
    memory.call("t1", "recall", &json!({}), 0).await;
    (memory, gateway, cache)
}

#[tokio::test]
async fn a_purge_that_failed_finishes_before_the_next_call_is_served() {
    let (memory, gateway, cache) = memory();
    cache.lock().expect("cache").purges_failing = 1;
    let denied = ok(json!({ "projectId": "prj_1", "enabled": true, "generation": 1, "access": { "read": false } }));
    FakeGateway::script(&gateway.state, [denied, on(1)]);
    FakeGateway::script(&gateway.snapshot, [snapshot(json!([note("note_aaaa", 1, "A", "a")]))]);
    FakeGateway::script(&gateway.changes, [changes(json!([]), "c1")]);

    // Access went, and the notes did not leave: neither refused as denied for good nor sent to today's path.
    let first = text(&memory.call("t1", "recall", &json!({}), 0).await);
    assert_eq!(first["retryable"], true);
    // Access is back. The purge finishes first, then the state route is asked again.
    let second = text(&memory.call("t1", "recall", &json!({}), 0).await);
    assert_eq!(ids(&second), ["note_aaaa"]);
    assert_eq!(cache.lock().expect("cache").purges_failing, 0);
    assert_eq!(gateway.called("state"), 2);
}

#[tokio::test]
async fn a_retry_that_finds_access_gone_does_not_say_its_first_send_failed() {
    let (memory, gateway, _) = memory();
    FakeGateway::script(&gateway.state, [on(1)]);
    FakeGateway::script(&gateway.snapshot, [snapshot(json!([]))]);
    FakeGateway::script(
        &gateway.changes,
        [changes(json!([]), "c1"), error(403, "memory_read_forbidden")],
    );
    FakeGateway::script(&gateway.write, [Err("connection reset".into())]);
    let (arguments, now) = operation();
    text(&memory.call("t1", "remember", &arguments, now).await);
    let retry = text(&memory.call("t1", "remember", &arguments, now).await);
    assert_eq!(retry["message"], answers::DENIED_UNKNOWN);
}

#[test]
fn a_call_out_of_time_keeps_an_answer_gateway_already_gave() {
    let operations = Operations::in_memory().expect("open");
    let (arguments, now) = operation();
    let id = arguments["operationId"].as_str().expect("id");
    let request = crate::project_memory::request::derive("remember", &arguments, "prj_1", 1, None).expect("a create");
    operations.begin(id, "t1", &arguments, &request, now).expect("recorded");
    let saved = answers::done(json!({ "message": answers::SAVED }), "prj_1");
    operations.settle(id, Stage::Confirmed, &saved).expect("settled");
    assert_eq!(not_reached(&operations, "prj_1", &arguments), saved);
}

#[test]
fn todays_path_answers_from_a_record_only_for_the_same_change() {
    let operations = Operations::in_memory().expect("open");
    let (arguments, now) = operation();
    let id = arguments["operationId"].as_str().expect("id");
    let request = crate::project_memory::request::derive("remember", &arguments, "prj_1", 1, None).expect("a create");
    operations.begin(id, "t1", &arguments, &request, now).expect("recorded");
    let saved = answers::done(json!({ "message": answers::SAVED }), "prj_1");
    operations.settle(id, Stage::Confirmed, &saved).expect("settled");

    assert_eq!(
        recorded(&operations, "prj_1", "t1", "remember", &arguments, now),
        Handled::Answer(saved)
    );
    let mut changed = arguments.clone();
    changed["text"] = json!("other words");
    let Handled::Answer(other) = recorded(&operations, "prj_1", "t1", "remember", &changed, now) else {
        panic!("answered");
    };
    let other: Value = serde_json::from_str(other["content"][0]["text"].as_str().expect("text")).expect("json");
    assert_eq!(other["message"], answers::OTHER_CHANGE);
    let Handled::Answer(forget) = recorded(&operations, "prj_1", "t1", "forget", &arguments, now) else {
        panic!("answered");
    };
    assert_eq!(forget["isError"], true);
}
