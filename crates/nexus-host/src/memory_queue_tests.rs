use nexus_agent_memory::{Scope, Source};

use super::*;
use crate::app_relay::AppRelay;
use crate::server::Hub;

fn queue(root: &std::path::Path) -> MemoryQueue {
    MemoryQueue::new(
        root.join("memory-queue.json"),
        root.join("memory-copy"),
        Arc::new(|thread: &str| (thread == "t1").then(|| ("codex".to_string(), PathBuf::from("/nowhere")))),
    )
}

fn message(name: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": name, "arguments": arguments}})
}

/// The tool's result, and whether it is an error.
fn result(answer: &Value) -> (Value, bool) {
    let text = answer["result"]["content"][0]["text"].as_str().expect("text");
    let value = serde_json::from_str(text).unwrap_or_else(|_| json!(text));
    (value, answer["result"]["isError"] == true)
}

fn shown(queue: &MemoryQueue) -> Vec<String> {
    let mut texts: Vec<String> = queue
        .copy
        .copied_notes()
        .expect("read")
        .notes
        .into_iter()
        .map(|note| note.text)
        .collect();
    texts.sort();
    texts
}

/// The notes the app sends: one shared note.
fn fresh(root: &std::path::Path) -> (CloudNotes, nexus_agent_memory::Uuid) {
    let app = Store::new(root.join("app"));
    app.set_enabled(true).expect("memory on");
    let note = app
        .remember(Scope::Shared, Source::Person, "From the app")
        .expect("a note");
    let copy = app
        .cloud_notes(None, nexus_agent_memory::Sharing::Shared)
        .expect("read")
        .expect("memory is on");
    (copy, note.id)
}

#[test]
fn a_write_with_no_app_waits_on_disk_and_recall_sees_it() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let answer = kept
        .answer("t1", &message("remember", json!({"text": "Use the VPN"})), false)
        .expect("kept here");
    assert_eq!(answer["id"], 7);
    let (value, failed) = result(&answer);
    assert!(!failed, "{answer}");
    assert_eq!(value["kept"], tools::QUEUED);
    assert_eq!(shown(&kept), ["Use the VPN"]);

    // The host started again: the change still waits, with the session and the agent that made it.
    let again = queue(tmp.path());
    let next = again.next(None).expect("read").expect("a change");
    assert_eq!(value["id"], next.id.to_string());
    assert_eq!((next.session.as_str(), next.agent.as_str()), ("t1", "codex"));
    assert_eq!(again.next(Some(next.id)).expect("removed"), None);

    // A refused write keeps nothing.
    let refused = message("remember", json!({"text": "x", "scope": "personal"}));
    let (_, failed) = result(&again.answer("t1", &refused, false).expect("answered here"));
    assert!(failed);
    assert_eq!(again.next(None).expect("read"), None);
}

#[test]
fn a_fresh_copy_hides_no_change_that_waits() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let (copy, note) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    let write = |name: &str, arguments: Value| kept.answer("t1", &message(name, arguments), false).expect("kept");
    write("remember", json!({"text": "New"}));
    write("edit", json!({"id": note, "text": "Edited here"}));
    assert_eq!(shown(&kept), ["Edited here", "New"]);

    // An app that takes no changes (an older one) sends its copy: both still show.
    kept.install(copy.clone()).expect("installed");
    assert_eq!(shown(&kept), ["Edited here", "New"]);
    // Memory is off there, so its copy is empty: what waits stays.
    kept.install(CloudNotes::default()).expect("installed");
    assert_eq!(shown(&kept), ["New"]);

    // Once the app is done with both, its copy is the whole truth.
    let first = kept.next(None).expect("read").expect("a change");
    let second = kept.next(Some(first.id)).expect("read").expect("a change");
    assert_eq!(kept.next(Some(second.id)).expect("read"), None);
    kept.install(copy).expect("installed");
    assert_eq!(shown(&kept), ["From the app"]);
}

#[test]
fn with_an_app_connected_only_a_note_that_waits_stays_here() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let saved = kept
        .answer("t1", &message("remember", json!({"text": "Draft"})), false)
        .expect("kept");
    let id = result(&saved).0["id"].clone();
    for other in [
        message("remember", json!({"text": "Live"})),
        message("forget", json!({"id": nexus_agent_memory::Uuid::new_v4()})),
    ] {
        assert_eq!(kept.answer("t1", &other, true), None, "it goes to the app");
    }
    // The app does not have this note yet: the edit waits behind it.
    let edit = message("edit", json!({"id": id, "text": "Final"}));
    assert!(!result(&kept.answer("t1", &edit, true).expect("kept")).1);
    assert_eq!(shown(&kept), ["Final"]);
}

/// `recall` on the host's socket is the host's own: with no app connected it reads the copy with what waits on top, and
/// a write still waits as before, with the operation id it left with.
#[test]
fn the_host_answers_recall_from_the_copy_and_never_asks_the_app() {
    let tmp = tempfile::tempdir().expect("a folder");
    let relay = AppRelay::bind(Hub::new(), Arc::new(|| ("gw|acme".into(), "me".into()))).expect("bind");
    let kept = Arc::new(queue(tmp.path()));
    kept.install(fresh(tmp.path()).0).expect("installed");
    relay.keep_memory(kept.clone());
    let token = relay.grant("t1", "gw|acme", "ns_1", "me");
    let written = nexus_workbench::memory::relay_write(&relay.address(), &token, "remember", &json!({"text": "Waits"}));
    assert_ne!(written["isError"], true, "{written}");

    let reply = |token: &str| {
        let reply = nexus_workbench::memory::relay_call(&relay.address(), token, "recall", &json!({"query": "the"}))
            .expect("a reply");
        serde_json::from_str::<Value>(reply.trim()).expect("json")
    };
    let recalled = reply(&token);
    let (value, failed) = result(&recalled);
    assert!(!failed, "{recalled}");
    let mut texts: Vec<&str> = value["notes"]
        .as_array()
        .expect("notes")
        .iter()
        .filter_map(|note| note["text"].as_str())
        .collect();
    texts.sort();
    assert_eq!(texts, ["From the app"]);
    let all = nexus_workbench::memory::relay_call(&relay.address(), &token, "recall", &json!({})).expect("a reply");
    assert!(all.contains("Waits"), "{all}");

    // A session the host does not know: an error with no result, so the session reads its copy itself.
    let stranger = relay.grant("t2", "gw|acme", "ns_2", "me");
    let unknown = reply(&stranger);
    assert!(unknown["result"].is_null() && unknown["error"].is_object(), "{unknown}");

    let change = kept.next(None).expect("read").expect("the write waits");
    assert_eq!(change.session, "t1");
}

/// The agent's call on the host's socket, with no app connected, is kept instead of refused.
#[test]
fn the_relay_keeps_a_write_while_no_app_is_connected() {
    let tmp = tempfile::tempdir().expect("a folder");
    let relay = AppRelay::bind(Hub::new(), Arc::new(|| ("gw|acme".into(), "me".into()))).expect("bind");
    relay.keep_memory(Arc::new(queue(tmp.path())));
    let token = relay.grant("t1", "gw|acme", "ns_1", "me");
    let arguments = json!({"text": "Kept"});
    let result = nexus_workbench::memory::relay_write(&relay.address(), &token, "remember", &arguments);
    assert_ne!(result["isError"], true, "{result}");
    assert!(result.to_string().contains("Kept on this machine"), "{result}");
    // A credential that is not the run's keeps nothing.
    let refused = nexus_workbench::memory::relay_write(&relay.address(), "wrong", "remember", &arguments);
    assert_eq!(refused["isError"], true);
    let waiting = relay.memory_queue().expect("the queue");
    let first = waiting.next(None).expect("read").expect("a change");
    assert_eq!(waiting.next(Some(first.id)).expect("read"), None);
}

/// A write with `operationId`, marked as the session's first try or not.
fn write(operation: &str, first: bool) -> Value {
    let mut message = message("remember", json!({"text": "Use the VPN", "operationId": operation}));
    if first {
        message["params"][OPERATION_NEW] = true.into();
    }
    message
}

#[test]
fn a_retry_while_its_change_waits_gets_the_first_answer_and_keeps_nothing_twice() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let first = kept.answer("t1", &write("op-1", true), false).expect("kept here");
    let retry = kept.answer("t1", &write("op-1", false), false).expect("answered here");
    assert_eq!(result(&retry), result(&first));
    assert!(!result(&first).1, "{first}");
    assert_eq!(kept.queue.changes().expect("read").len(), 1);
    // Also with an app connected: the change still waits here.
    let connected = kept.answer("t1", &write("op-1", false), true).expect("answered here");
    assert_eq!(result(&connected), result(&first));
    assert_eq!(kept.queue.changes().expect("read").len(), 1);
}

#[test]
fn a_retry_after_its_change_went_to_the_app_is_refused_and_keeps_nothing() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    kept.answer("t1", &write("op-1", true), false).expect("kept here");
    let change = kept.queue.changes().expect("read")[0].id;
    kept.next(Some(change)).expect("the app took it");
    let (answer, failed) = result(&kept.answer("t1", &write("op-1", false), false).expect("answered here"));
    assert!(failed);
    assert_eq!(answer["message"], UNKNOWN_RETRY);
    // With an app connected too: a retry is answered here, never handed on.
    let retry = kept.answer("t1", &write("op-1", false), true).expect("answered here");
    assert_eq!(result(&retry).0["message"], UNKNOWN_RETRY);
    // A retry this host never saw is refused the same way.
    let unknown = kept.answer("t1", &write("op-2", false), false).expect("answered here");
    assert_eq!(result(&unknown).0["message"], UNKNOWN_RETRY);
    assert!(kept.queue.changes().expect("read").is_empty());
}

#[test]
fn a_first_try_is_kept_as_today() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    kept.answer("t1", &write("op-1", true), false).expect("kept here");
    kept.answer("t1", &write("op-2", true), false).expect("kept here");
    assert_eq!(kept.queue.changes().expect("read").len(), 2);
    // With an app connected and nothing waiting for its note, a first try goes to the app.
    let tmp = tempfile::tempdir().expect("a folder");
    assert!(queue(tmp.path()).answer("t1", &write("op-3", true), true).is_none());
}

#[test]
fn a_retry_gets_the_kept_answer_only_for_the_same_change_from_the_same_session() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    kept.answer("t1", &write("op-1", true), false).expect("kept here");
    let mut other_words = write("op-1", false);
    other_words["params"]["arguments"]["text"] = json!("Something else");
    let mut forget = write("op-1", false);
    forget["params"]["name"] = json!("forget");
    for (thread, message) in [("t2", write("op-1", false)), ("t1", other_words), ("t1", forget)] {
        let (answer, failed) = result(&kept.answer(thread, &message, false).expect("answered here"));
        assert!(failed);
        assert_eq!(answer["message"], OTHER_CHANGE, "{thread} {message}");
    }
    assert_eq!(kept.queue.changes().expect("read").len(), 1);
}

#[test]
fn a_retry_after_a_restart_still_gets_its_answer_and_a_record_with_no_change_is_unknown() {
    let tmp = tempfile::tempdir().expect("a folder");
    let first = queue(tmp.path())
        .answer("t1", &write("op-1", true), false)
        .expect("kept here");
    // The host restarted: a new queue on the same files.
    let kept = queue(tmp.path());
    let retry = kept.answer("t1", &write("op-1", false), false).expect("answered here");
    assert_eq!(result(&retry), result(&first));
    assert_eq!(kept.queue.changes().expect("read").len(), 1);

    // A crash after the record and before the change was queued: the retry is unknown, and nothing is kept.
    let message = write("op-2", true);
    let record = Operation {
        change: nexus_agent_memory::Uuid::new_v4(),
        answer: json!({}),
        thread: "t1".into(),
        tool: "remember".into(),
        call: digest(&message["params"]["arguments"]),
    };
    kept.record("op-2", record).expect("recorded");
    let (answer, failed) = result(&kept.answer("t1", &write("op-2", false), false).expect("answered here"));
    assert!(failed);
    assert_eq!(answer["message"], UNKNOWN_RETRY);
    assert_eq!(kept.queue.changes().expect("read").len(), 1);
}

#[test]
fn a_retry_record_keeps_no_note_text_and_goes_with_its_change() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    kept.answer("t1", &write("op-1", true), false).expect("kept here");
    let on_disk = std::fs::read_to_string(&kept.operations).expect("the records");
    assert!(
        on_disk.contains("op-1") && !on_disk.contains("Use the VPN"),
        "{on_disk}"
    );
    // The same call in another key order is the same change.
    let reordered = json!({"operationId": "op-1", "text": "Use the VPN"});
    assert_eq!(digest(&reordered), digest(&write("op-1", true)["params"]["arguments"]));

    let change = kept.queue.changes().expect("read")[0].id;
    kept.next(Some(change)).expect("the app took it");
    assert!(kept.operations().expect("the records").is_empty());
}

#[test]
fn records_that_do_not_read_are_never_written_over() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let first = kept.answer("t1", &write("op-1", true), false).expect("kept here");
    let records = std::fs::read(&kept.operations).expect("the records");
    std::fs::write(&kept.operations, b"not json").expect("damage");

    // A new tracked change is refused, and the app's ack of another change leaves the file alone.
    let (_, failed) = result(&kept.answer("t1", &write("op-2", true), false).expect("answered here"));
    assert!(failed);
    assert_eq!(kept.queue.changes().expect("read").len(), 1);
    assert_eq!(std::fs::read(&kept.operations).expect("the records"), b"not json");

    // Once the file reads again, the first change's retry gets its answer.
    std::fs::write(&kept.operations, records).expect("repair");
    let retry = kept.answer("t1", &write("op-1", false), false).expect("answered here");
    assert_eq!(result(&retry), result(&first));
}

/// The queue at `root`, with its retry records on `disk` and its changes in `changes`.
fn queue_on(root: &std::path::Path, changes: Box<dyn Changes>, disk: Arc<dyn Disk>) -> MemoryQueue {
    MemoryQueue::on(
        changes,
        root.join("memory-queue.operations.json"),
        disk,
        root.join("memory-copy"),
        Arc::new(|thread: &str| (thread == "t1").then(|| ("codex".to_string(), PathBuf::from("/nowhere")))),
    )
}

#[test]
fn a_crash_at_any_step_of_saving_the_retry_records_loses_no_kept_operation() {
    let tmp = tempfile::tempdir().expect("a folder");
    let changes = || Box::new(ChangeQueue::new(tmp.path().join("memory-queue.json")));
    let disk = Arc::new(fakes::CrashDisk::default());
    let kept = queue_on(tmp.path(), changes(), disk.clone());
    kept.answer("t1", &write("op-1", true), false).expect("kept here");
    let before = disk.steps();
    let mut second = write("op-2", true);
    second["params"]["arguments"]["text"] = json!("Use the proxy");
    kept.answer("t1", &second, false).expect("kept here");
    let after = disk.steps();
    assert!(after > before, "the second save took steps");

    // The machine stops after each step of the second save: the first record always survives, whole, and the second
    // one has once the save returned, before its change was queued.
    for step in before..=after {
        let crashed = queue_on(tmp.path(), changes(), Arc::new(disk.crashed_after(step)));
        let known = crashed
            .operations()
            .unwrap_or_else(|error| panic!("a crash after step {step} left records that do not read: {error}"));
        assert!(known.contains_key("op-1"), "a crash after step {step} lost op-1");
        if step == after {
            assert!(
                known.contains_key("op-2"),
                "the saved record of op-2 did not outlive a crash"
            );
            let retry = crashed
                .answer("t1", &write("op-1", false), false)
                .expect("answered here");
            assert!(!result(&retry).1, "{retry}");
        }
    }
}

#[test]
fn a_change_whose_queue_does_not_read_back_is_kept_once_and_shows() {
    let tmp = tempfile::tempdir().expect("a folder");
    let changes = Arc::new(fakes::FlakyChanges::new(tmp.path().join("memory-queue.json")));
    let kept = queue_on(tmp.path(), Box::new(changes.clone()), Arc::new(Files));
    changes.fail_after_push();

    // The change is on disk once pushed: it is kept, and the copy shows it, so recall finds it and the agent does not
    // make it again.
    let first = kept.answer("t1", &write("op-1", true), false).expect("kept here");
    assert!(!result(&first).1, "{first}");
    assert_eq!(result(&first).0["kept"], tools::QUEUED);
    assert_eq!(shown(&kept), ["Use the VPN"]);

    // While the queue still does not read, a retry is refused as unknown and keeps nothing.
    let retry = kept.answer("t1", &write("op-1", false), false).expect("answered here");
    assert_eq!(result(&retry).0["message"], UNKNOWN_RETRY);
    changes.read_again();
    assert_eq!(changes.inner.changes().expect("read").len(), 1);

    // Once it reads, the retry gets the first answer, and there is still one change.
    let retry = kept.answer("t1", &write("op-1", false), false).expect("answered here");
    assert_eq!(result(&retry), result(&first));
    assert_eq!(changes.inner.changes().expect("read").len(), 1);
}

#[test]
fn a_copy_that_withdraws_the_notes_takes_effect_while_the_queue_does_not_read() {
    let tmp = tempfile::tempdir().expect("a folder");
    let changes = Arc::new(fakes::FlakyChanges::new(tmp.path().join("memory-queue.json")));
    let kept = queue_on(tmp.path(), Box::new(changes.clone()), Arc::new(Files));
    let (copy, _) = fresh(tmp.path());
    kept.install(copy).expect("installed");
    kept.answer("t1", &message("remember", json!({"text": "Waits"})), false)
        .expect("kept here");
    assert_eq!(shown(&kept), ["From the app", "Waits"]);

    // Sharing went off in the app: its empty copy removes the app's notes, even while the queue does not read.
    changes.fail();
    kept.install(CloudNotes::default()).expect("installed");
    assert!(
        shown(&kept).iter().all(|text| text != "From the app"),
        "{:?}",
        shown(&kept)
    );

    // The change still waits, and shows again once the queue reads.
    changes.read_again();
    kept.repair().expect("repaired");
    assert_eq!(shown(&kept), ["Waits"]);
}

#[test]
fn a_kept_change_the_copy_missed_shows_again_at_the_next_write_and_at_a_repair() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let (copy, _) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    kept.answer("t1", &message("remember", json!({"text": "Waits"})), false)
        .expect("kept here");
    // The machine stopped after the push, before the copy took the change.
    kept.copy.install_copy(&copy).expect("the copy as before");
    assert_eq!(shown(&kept), ["From the app"]);

    kept.answer("t1", &message("remember", json!({"text": "Next"})), false)
        .expect("kept here");
    assert_eq!(shown(&kept), ["From the app", "Next", "Waits"]);

    // At a host start.
    kept.copy.install_copy(&copy).expect("the copy as before");
    kept.repair().expect("repaired");
    assert_eq!(shown(&kept), ["From the app", "Next", "Waits"]);
}

#[test]
fn with_an_app_connected_a_queue_that_does_not_read_keeps_a_note_change_from_the_app() {
    let tmp = tempfile::tempdir().expect("a folder");
    let changes = Arc::new(fakes::FlakyChanges::new(tmp.path().join("memory-queue.json")));
    let kept = queue_on(tmp.path(), Box::new(changes.clone()), Arc::new(Files));
    let saved = kept
        .answer("t1", &message("remember", json!({"text": "Draft"})), false)
        .expect("kept");
    let id = result(&saved).0["id"].clone();

    // The app could take the edit before the change it waits behind: it is refused here, never sent there.
    changes.fail();
    let edit = message("edit", json!({"id": id, "text": "Final"}));
    let (_, failed) = result(&kept.answer("t1", &edit, true).expect("answered here"));
    assert!(failed);
    changes.read_again();
    assert_eq!(changes.inner.changes().expect("read").len(), 1);
}
