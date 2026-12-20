use serde_json::json;

use super::*;
use crate::project_memory::fakes::{FAKE_INSTANCE, FakeCache, FakeGateway, error, note, ok, refused, replayed};

const NOW: u64 = 1_797_000_000;

/// A cache that pulled before, and the changes page each pull reads.
fn synced() -> FakeCache {
    FakeCache {
        cursor: Some("c1".into()),
        access: Some(true),
        generation: Some(1),
        ..FakeCache::default()
    }
}

fn caught_up(generation: u64) -> Sent {
    ok(json!({ "changes": [], "cursor": "c1", "hasMore": false, "generation": generation }))
}

fn pulls(gateway: &FakeGateway, generation: u64, times: usize) {
    FakeGateway::script(&gateway.changes, (0..times).map(|_| caught_up(generation)));
}

fn remember(text: &str) -> Value {
    json!({ "text": text, "operationId": uuid::Uuid::now_v7().to_string() })
}

fn text(answer: &Wrote) -> Value {
    let Wrote::Answer(answer) = answer else {
        panic!("an answer, not {answer:?}");
    };
    let mut text: Value = serde_json::from_str(answer["content"][0]["text"].as_str().expect("text")).expect("json");
    text["isError"] = answer["isError"].clone();
    text
}

async fn call(
    gateway: &FakeGateway,
    cache: &mut FakeCache,
    operations: &Operations,
    tool: &str,
    arguments: &Value,
) -> Wrote {
    let call = Call {
        project: "prj_1",
        thread: "t1",
        tool,
        arguments,
        now_secs: uuid_secs(arguments),
        fresh: true,
    };
    write(gateway, cache, operations, &call)
        .await
        .expect("no local failure")
}

/// The operation's own time, so `fresh` holds whatever the test clock says.
fn uuid_secs(arguments: &Value) -> u64 {
    arguments["operationId"]
        .as_str()
        .and_then(|id| uuid::Uuid::parse_str(id).ok())
        .and_then(|id| id.get_timestamp())
        .map_or(NOW, |stamp| stamp.to_unix().0)
}

#[tokio::test]
async fn a_save_is_acknowledged_only_after_gateway_commits_it() {
    let (gateway, operations, mut cache) = (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
    let arguments = remember("Deploys need the VPN");
    pulls(&gateway, 1, 1);
    let request = request::derive("remember", &arguments, "prj_1", 1, None, "test-instance").expect("a create");
    FakeGateway::script(
        &gateway.write,
        [ok(note(
            &request.note,
            1,
            "Deploys need the VPN",
            "Deploys need the VPN",
        ))],
    );
    let answer = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    assert_eq!(answer["message"], answers::SAVED);
    assert_eq!(
        (answer["scope"].as_str(), answer["isError"].as_bool()),
        (Some("project"), None)
    );
    assert_eq!(gateway.writes.lock().expect("writes").clone(), [request]);
}

#[tokio::test]
async fn every_saved_answer_names_its_version_or_says_to_recall_for_it() {
    // Gateway commits it: "saved", with the version an edit needs.
    let (gateway, operations, mut cache) = (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
    let arguments = remember("Committed");
    pulls(&gateway, 1, 1);
    let request = request::derive("remember", &arguments, "prj_1", 1, None, FAKE_INSTANCE).expect("a create");
    FakeGateway::script(&gateway.write, [ok(note(&request.note, 1, "Committed", "Committed"))]);
    let answer = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    assert_eq!(answer["message"], answers::SAVED);
    assert_eq!(answer["version"], request::version(1, 1, FAKE_INSTANCE, &request.note));

    // A retry commits after the cache can no longer be named: still "saved", and no version that names nothing.
    let (gateway, operations, mut cache) = (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
    let arguments = remember("Lost answer");
    pulls(&gateway, 1, 2);
    let request = request::derive("remember", &arguments, "prj_1", 1, None, FAKE_INSTANCE).expect("a create");
    FakeGateway::script(
        &gateway.write,
        [
            Err("connection reset".into()),
            ok(note(&request.note, 1, "Lost answer", "Lost answer")),
        ],
    );
    text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    cache.no_instance = true;
    let answer = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    assert_eq!(answer["message"], answers::SAVED);
    assert!(answer.get("version").is_none(), "{answer}");
    assert_eq!(answer["versionUnknown"], answers::RECALL_FOR_VERSION);
}

#[tokio::test]
async fn a_success_the_host_cannot_read_is_not_claimed_as_saved() {
    let (gateway, operations, mut cache) = (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
    let arguments = remember("Unreadable");
    pulls(&gateway, 1, 1);
    FakeGateway::script(&gateway.write, [ok(json!({ "unexpected": true }))]);
    let answer = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    assert_eq!(
        (answer["retryable"].as_bool(), &answer["operationId"]),
        (Some(true), &arguments["operationId"])
    );
    let record = operations
        .get(arguments["operationId"].as_str().expect("id"))
        .expect("read")
        .expect("recorded");
    assert_eq!(record.stage, Stage::Pending);
}

#[tokio::test]
async fn a_retry_names_the_same_change_and_its_refusal_after_a_lost_answer_settles_nothing() {
    for (refusal, message) in [
        (error(409, "project_memory_off"), answers::UNKNOWN_NOW),
        (error(403, "memory_write_forbidden"), answers::UNKNOWN_NOW),
        // The note's ID exists, but only Gateway's replay of this key proves this change made it.
        (
            refused(409, "note_exists", json!({ "revision": 1, "deleted": false })),
            answers::UNKNOWN_NOW,
        ),
    ] {
        let (gateway, operations, mut cache) =
            (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
        let arguments = remember("Lost answer");
        pulls(&gateway, 1, 3);
        FakeGateway::script(&gateway.write, [Err("connection reset".into()), refusal]);
        text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);

        // The same operationId with other words is another change: refused, and nothing is sent.
        let mut other = arguments.clone();
        other["text"] = json!("Other words");
        let answer = text(&call(&gateway, &mut cache, &operations, "remember", &other).await);
        assert_eq!(answer["message"], answers::OTHER_CHANGE);
        assert_eq!(gateway.called("write"), 1);

        // Memory went off, or writing was taken away, between the first send and the retry: the first send may
        // have committed.
        let retry = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
        assert_eq!(retry["message"], message);
    }
}

#[tokio::test]
async fn a_settled_write_is_not_answered_again_once_access_is_gone() {
    let (gateway, operations, mut cache) = (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
    let arguments = remember("Settled");
    pulls(&gateway, 1, 1);
    FakeGateway::script(&gateway.write, [ok(note("note_abcdefgh", 1, "S", "Settled"))]);
    text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    FakeGateway::script(&gateway.changes, [error(403, "memory_read_forbidden")]);
    assert_eq!(
        call(&gateway, &mut cache, &operations, "remember", &arguments).await,
        Wrote::Moved(State::Denied)
    );
}

#[tokio::test]
async fn a_reset_takes_every_recorded_text_before_the_snapshot_is_read() {
    let (gateway, operations, mut cache) = (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
    let arguments = remember("Purged secret");
    pulls(&gateway, 1, 1);
    FakeGateway::script(&gateway.write, [Err("connection reset".into())]);
    text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    assert!(!operations.texts().is_empty());

    // The retry's pull meets a reset, and the snapshot after it gets no answer.
    FakeGateway::script(
        &gateway.changes,
        [refused(410, "memory_reset_required", json!({ "reason": "purged" }))],
    );
    FakeGateway::script(&gateway.snapshot, [Err("timed out".into())]);
    text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    assert!(operations.texts().is_empty());
    assert_eq!(gateway.called("write"), 1);
}

#[tokio::test]
async fn a_transient_failure_is_not_claimed_as_saved_and_a_retry_sends_the_same_request() {
    for failure in [
        Err("timed out".to_string()),
        error(503, "unavailable"),
        error(401, "unauthorized"),
    ] {
        let (gateway, operations, mut cache) =
            (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
        let arguments = remember("Rotate the keys monthly");
        pulls(&gateway, 1, 3);
        FakeGateway::script(&gateway.write, [failure]);
        let first = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
        assert_eq!(first["isError"], true);
        assert_eq!(first["retryable"], true);
        assert_eq!(first["operationId"], arguments["operationId"]);
        assert!(!first["message"].as_str().expect("message").starts_with("Saved"));

        // Gateway committed the first send after all: the retry gets its replay.
        FakeGateway::script(
            &gateway.write,
            [replayed(
                json!({ "id": "note_x1234567", "projectId": "prj_1", "revision": 1 }),
            )],
        );
        let retry = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
        assert_eq!(retry["message"], answers::SAVED);
        let writes = gateway.writes.lock().expect("writes").clone();
        assert_eq!(writes.len(), 2);
        assert_eq!(writes[0], writes[1], "the same key, note, generation and body");
    }
}

#[tokio::test]
async fn a_settled_write_answers_from_its_record_and_is_never_sent_again() {
    let (gateway, operations, mut cache) = (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
    let arguments = remember("Pin the toolchain");
    pulls(&gateway, 1, 2);
    FakeGateway::script(
        &gateway.write,
        [ok(note("note_abcdefgh", 1, "Pin", "Pin the toolchain"))],
    );
    let first = call(&gateway, &mut cache, &operations, "remember", &arguments).await;
    let again = call(&gateway, &mut cache, &operations, "remember", &arguments).await;
    assert_eq!(first, again);
    assert_eq!(gateway.called("write"), 1);

    // Another session's operation ID is not this one's to settle.
    let other = Call {
        project: "prj_1",
        thread: "t2",
        tool: "remember",
        arguments: &arguments,
        now_secs: uuid_secs(&arguments),
        fresh: true,
    };
    let answer = write(&gateway, &mut cache, &operations, &other)
        .await
        .expect("answered");
    assert_eq!(text(&answer)["message"], answers::NOT_THIS_SESSION);
}

#[tokio::test]
async fn a_reset_since_the_write_voids_it_and_it_is_never_sent_again() {
    let (gateway, operations, mut cache) = (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
    cache
        .notes
        .insert("note_old1".into(), note("note_old1", 1, "Old", "purged text"));
    let arguments = remember("Old generation");
    pulls(&gateway, 1, 1);
    FakeGateway::script(
        &gateway.write,
        [refused(409, "memory_generation_changed", json!({ "generation": 2 }))],
    );
    // The cache dropped its cursor with the old notes: the retry's pull reads a snapshot.
    FakeGateway::script(
        &gateway.snapshot,
        [ok(
            json!({ "notes": [], "cursor": "c1", "nextPageToken": null, "generation": 2 }),
        )],
    );
    pulls(&gateway, 2, 2);
    let first = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    assert_eq!(first["message"], answers::RESET);
    assert!(first["retryable"].is_null());
    assert!(cache.texts().is_empty(), "the old generation's text left the cache");
    let retry = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    assert_eq!(retry["message"], answers::VOID);
    assert_eq!(gateway.called("write"), 1);
    assert!(operations.texts().is_empty());
}

#[tokio::test]
async fn an_answer_that_proves_nothing_was_saved_says_so() {
    for (answer, message) in [
        (
            refused(412, "version_mismatch", json!({ "revision": 3 })),
            answers::CHANGED,
        ),
        (
            refused(409, "note_deleted", json!({ "revision": 4 })),
            answers::NOTE_GONE,
        ),
        (error(403, "memory_write_forbidden"), answers::READ_ONLY),
        (error(409, "project_memory_off"), answers::OFF),
        // A first send that meets its note's ID already there was not made by this call.
        (
            refused(409, "note_exists", json!({ "revision": 1, "deleted": false })),
            answers::NOTE_EXISTS,
        ),
    ] {
        let (gateway, operations, mut cache) =
            (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
        cache
            .notes
            .insert("note_abcdefgh".into(), note("note_abcdefgh", 2, "T", "old"));
        let edit = json!({ "id": "note_abcdefgh", "version": request::version(1, 2, FAKE_INSTANCE, "note_abcdefgh"), "text": "new", "operationId": uuid::Uuid::now_v7().to_string() });
        let arguments = if message == answers::NOTE_EXISTS {
            remember("again")
        } else {
            edit
        };
        let tool = if message == answers::NOTE_EXISTS {
            "remember"
        } else {
            "edit"
        };
        pulls(&gateway, 1, 2);
        FakeGateway::script(&gateway.write, [answer]);
        assert_eq!(
            text(&call(&gateway, &mut cache, &operations, tool, &arguments).await)["message"],
            message
        );
    }
}

#[tokio::test]
async fn lost_access_moves_the_project_and_no_answer_before_sending_records_nothing() {
    let (gateway, operations, mut cache) = (FakeGateway::default(), Operations::in_memory().expect("open"), synced());
    FakeGateway::script(&gateway.changes, [error(403, "memory_read_forbidden")]);
    let arguments = remember("x");
    assert_eq!(
        call(&gateway, &mut cache, &operations, "remember", &arguments).await,
        Wrote::Moved(State::Denied)
    );

    // The pull before the write got no answer: nothing went out, so the same call later is a new change.
    let arguments = remember("y");
    let answer = text(&call(&gateway, &mut cache, &operations, "remember", &arguments).await);
    assert_eq!(
        (answer["message"].as_str(), answer["retryable"].as_bool()),
        (Some(answers::UNREACHABLE), Some(true))
    );
    assert_eq!(gateway.called("write"), 0);
    assert!(
        operations
            .get(arguments["operationId"].as_str().expect("id"))
            .expect("read")
            .is_none()
    );
}
