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
    let next = again.next(None, |_| true).expect("read").expect("a change");
    assert_eq!(value["id"], next.id.to_string());
    assert_eq!((next.session.as_str(), next.agent.as_str()), ("t1", "codex"));
    assert_eq!(again.next(Some(next.id), |_| true).expect("removed"), None);

    // A refused write keeps nothing.
    let refused = message("remember", json!({"text": "x", "scope": "personal"}));
    let (_, failed) = result(&again.answer("t1", &refused, false).expect("answered here"));
    assert!(failed);
    assert_eq!(again.next(None, |_| true).expect("read"), None);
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
    let first = kept.next(None, |_| true).expect("read").expect("a change");
    let second = kept.next(Some(first.id), |_| true).expect("read").expect("a change");
    assert_eq!(kept.next(Some(second.id), |_| true).expect("read"), None);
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

/// The app reads any form of a UUID, so an edit that names a waiting note in another form waits behind it too (#2118).
#[test]
fn an_edit_naming_a_waiting_note_in_another_uuid_form_stays_here() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let saved = kept
        .answer("t1", &message("remember", json!({"text": "Draft"})), false)
        .expect("kept");
    let id = nexus_agent_memory::Uuid::parse_str(result(&saved).0["id"].as_str().expect("an id")).expect("a UUID");
    let edit = message("edit", json!({"id": id.simple().to_string(), "text": "Final"}));
    let answer = kept
        .answer("t1", &edit, true)
        .expect("it waits behind the first change");
    assert!(!result(&answer).1, "{answer}");
    assert_eq!(shown(&kept), ["Final"]);
    // An edit that names no note is refused here, as the app would refuse it.
    let unnamed = kept
        .answer("t1", &message("edit", json!({"text": "Final"})), true)
        .expect("answered here");
    assert!(result(&unnamed).1, "{unnamed}");
}

/// A queue that does not read refuses a change for sure: nothing was written, so its outcome is not unknown.
#[test]
fn a_queue_that_does_not_read_is_a_refusal_not_an_unknown_outcome() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    std::fs::write(tmp.path().join("memory-queue.json"), b"not json").expect("damage");
    let answer = kept
        .answer("t1", &message("remember", json!({"text": "Draft"})), false)
        .expect("answered here");
    let (value, failed) = result(&answer);
    assert!(failed, "{answer}");
    assert_ne!(value["message"], UNKNOWN_RETRY, "{answer}");
}

/// A push whose folder sync failed after the rename still queued the change: it is kept, and shows (#2119).
#[test]
fn a_change_queued_before_a_failed_folder_sync_is_answered_as_kept() {
    let tmp = tempfile::tempdir().expect("a folder");
    let changes = Box::new(fakes::SyncFails(ChangeQueue::new(tmp.path().join("memory-queue.json"))));
    let kept = queue_on(tmp.path(), changes, Arc::new(ports::Files));
    let answer = kept.answer("t1", &write("op-1", true), false).expect("answered here");
    let (value, failed) = result(&answer);
    assert!(!failed, "{answer}");
    assert_eq!(value["kept"], tools::QUEUED);
    assert_eq!(shown(&kept), ["Use the VPN"]);
    // Its retry gets the same answer.
    let retry = kept.answer("t1", &write("op-1", false), false).expect("answered here");
    assert_eq!(result(&retry), result(&answer));
}

/// A push that fails before its rename changed nothing: the agent is told so, even when the queue does not read after.
#[test]
fn a_push_that_fails_before_its_rename_is_a_refusal_even_when_the_queue_then_does_not_read() {
    let tmp = tempfile::tempdir().expect("a folder");
    let changes = Box::new(fakes::DiskFails(tmp.path().join("memory-queue.json")));
    let kept = queue_on(tmp.path(), changes, Arc::new(ports::Files));
    let answer = kept.answer("t1", &write("op-1", true), false).expect("answered here");
    let (value, failed) = result(&answer);
    assert!(failed, "{answer}");
    assert_eq!(value["message"], "The note was not saved: the disk failed");
}

/// A queue at `root` that a test makes unreadable with the switch it answers.
fn flaky(root: &std::path::Path, crash_after_push: bool) -> (MemoryQueue, Arc<std::sync::atomic::AtomicBool>) {
    let unreadable = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let changes = Box::new(fakes::Flaky {
        queue: ChangeQueue::new(root.join("memory-queue.json")),
        unreadable: unreadable.clone(),
        crash_after_push,
    });
    (queue_on(root, changes, Arc::new(ports::Files)), unreadable)
}

/// What session t1's `recall` of every note answers.
fn recalled(queue: &MemoryQueue) -> String {
    queue.recall("t1", &message("recall", json!({}))).to_string()
}

fn set(switch: &std::sync::atomic::AtomicBool, on: bool) {
    switch.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// The host stopped after a change was queued and before the copy showed it: `recall` shows it after the restart.
#[test]
fn a_change_kept_just_before_a_crash_shows_at_the_next_recall() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, _) = flaky(tmp.path(), true);
    kept.install(fresh(tmp.path()).0).expect("installed");
    let write = message("remember", json!({"text": "Kept before the crash"}));
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| kept.answer("t1", &write, false)));
    assert!(crashed.is_err(), "the host stopped");
    assert_eq!(shown(&kept), ["From the app"], "the copy missed it");

    let restarted = queue(tmp.path());
    let all = recalled(&restarted);
    assert!(
        all.contains("Kept before the crash") && all.contains("From the app"),
        "{all}"
    );
}

/// A copy from the app takes effect while the queue does not read, and the waiting changes show again at the next
/// `recall` once it reads.
#[test]
fn a_copy_installed_while_the_queue_does_not_read_hides_waiting_changes_only_until_it_reads() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, unreadable) = flaky(tmp.path(), false);
    let (copy, _) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    kept.answer("t1", &message("remember", json!({"text": "Waits"})), false)
        .expect("kept");

    set(&unreadable, true);
    kept.install(copy).expect("the app's copy takes effect");
    assert_eq!(shown(&kept), ["From the app"]);
    set(&unreadable, false);
    let all = recalled(&kept);
    assert!(all.contains("Waits") && all.contains("From the app"), "{all}");
}

/// Sharing turned off while the queue does not read: the app's notes go, and no repair brings them back.
#[test]
fn a_withdrawal_while_the_queue_does_not_read_never_brings_the_apps_notes_back() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, unreadable) = flaky(tmp.path(), false);
    kept.install(fresh(tmp.path()).0).expect("installed");
    kept.answer("t1", &message("remember", json!({"text": "Waits"})), false)
        .expect("kept");

    set(&unreadable, true);
    kept.install(CloudNotes::default())
        .expect("the withdrawal takes effect");
    assert!(shown(&kept).is_empty());
    set(&unreadable, false);
    let all = recalled(&kept);
    assert!(all.contains("Waits") && !all.contains("From the app"), "{all}");
    let restarted = recalled(&queue(tmp.path()));
    assert!(!restarted.contains("From the app"), "{restarted}");
}

/// A queue at `root` that a test makes unreadable, on a disk that stops the host once armed, before it writes its stale
/// mark or, with `clear`, before it clears it, and fails the next read of the mark while its last switch is on
/// ([`fakes::StopBeforeMark`]).
fn stopping(root: &std::path::Path, clear: bool) -> (MemoryQueue, Switch, Switch, Switch) {
    let unreadable = Switch::default();
    let armed = Switch::default();
    let read_fails = Switch::default();
    let changes = Box::new(fakes::Flaky {
        queue: ChangeQueue::new(root.join("memory-queue.json")),
        unreadable: unreadable.clone(),
        crash_after_push: false,
    });
    let disk = fakes::StopBeforeMark {
        armed: armed.clone(),
        clear,
        read_fails: read_fails.clone(),
    };
    (queue_on(root, changes, Arc::new(disk)), unreadable, armed, read_fails)
}

type Switch = Arc<std::sync::atomic::AtomicBool>;

/// Sharing turned off, then on again, while the queue does not read, and the host stops right after it installs the
/// new copy: after the restart, the earlier withdrawal does not hide that copy (#2353), and the changes that wait show
/// on top of it.
#[test]
fn a_copy_sent_after_a_withdrawal_stays_when_the_host_stops_right_after_installing_it() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, unreadable, armed, _) = stopping(tmp.path(), false);
    let (copy, _) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    kept.answer("t1", &message("remember", json!({"text": "Waits"})), false)
        .expect("kept");
    set(&unreadable, true);
    kept.install(CloudNotes::default())
        .expect("the withdrawal takes effect");
    assert!(shown(&kept).is_empty());

    set(&armed, true);
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| kept.install(copy)));
    assert!(stopped.is_err(), "the host stopped after the install");
    let all = recalled(&queue(tmp.path()));
    assert!(all.contains("From the app") && all.contains("Waits"), "{all}");
}

/// A copy of the app's alone misses every waiting change, also when an older mark names only some of them: after a
/// stop before its `all` mark, each one shows again.
#[test]
fn a_copy_of_the_apps_alone_gets_every_waiting_change_over_an_older_mark() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, unreadable, armed, _) = stopping(tmp.path(), false);
    let (copy, _) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    for text in ["First", "Second"] {
        kept.answer("t1", &message("remember", json!({"text": text})), false)
            .expect("kept");
    }
    // The host stopped after it queued the second change, before the copy showed it.
    let second = kept.queue.changes().expect("read")[1].id;
    kept.mark(&Stale::Pending(vec![second])).expect("marked");

    set(&unreadable, true);
    set(&armed, true);
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| kept.install(copy)));
    assert!(stopped.is_err(), "the host stopped after the install");
    let all = recalled(&queue(tmp.path()));
    assert!(
        all.contains("From the app") && all.contains("First") && all.contains("Second"),
        "{all}"
    );
}

/// A copy is not published while an older host's withdrawal of every copy cannot be bound to the copies before it:
/// that mark would withdraw it at the next repair.
#[test]
fn a_copy_is_not_published_while_an_older_hosts_withdrawal_cannot_be_bound() {
    let tmp = tempfile::tempdir().expect("a folder");
    let changes = Box::new(ChangeQueue::new(tmp.path().join("memory-queue.json")));
    let kept = queue_on(tmp.path(), changes, Arc::new(fakes::MarkFails));
    std::fs::write(tmp.path().join("memory-queue.stale"), br#""withdrawn""#).expect("the older mark");
    assert!(kept.install(fresh(tmp.path()).0).is_err());
    assert_eq!(kept.copy.copy_mark(), None, "nothing was published");
}

/// The mark reads once while a copy is installed: a read that fails, then one that works, never give the copy a
/// generation the withdrawal covers.
#[test]
fn a_copy_installed_while_the_mark_reads_only_once_stays_after_a_stop() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, unreadable, armed, read_fails) = stopping(tmp.path(), true);
    let (copy, _) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    // Withdrawn while the queue does not read: the mark stays, and covers the copies so far.
    set(&unreadable, true);
    kept.install(CloudNotes::default())
        .expect("the withdrawal takes effect");
    set(&unreadable, false);

    set(&read_fails, true);
    set(&armed, true);
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| kept.install(copy)));
    assert!(stopped.is_err(), "the host stopped after the install");
    let all = recalled(&queue(tmp.path()));
    assert!(all.contains("From the app"), "{all}");
}

/// A withdrawal an older host marked covers every copy. A copy the app sends after it stays all the same when the
/// host stops right after installing it (#2353).
#[test]
fn an_older_hosts_withdrawal_does_not_hide_a_copy_sent_after_it() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, _, armed, _) = stopping(tmp.path(), true);
    let (copy, _) = fresh(tmp.path());
    // The older host withdrew the copy and left its mark.
    std::fs::write(tmp.path().join("memory-queue.stale"), br#""withdrawn""#).expect("the older mark");

    // The host stops before it clears the mark.
    set(&armed, true);
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| kept.install(copy)));
    assert!(stopped.is_err(), "the host stopped after the install");
    let all = recalled(&queue(tmp.path()));
    assert!(all.contains("From the app"), "{all}");
}

/// A withdrawal whose removal did not finish (here, the mark is set and the copy still holds the app's notes) never
/// comes back as those notes: not through the host's `recall`, and not after a restart.
#[test]
fn a_withdrawal_that_did_not_finish_never_shows_the_apps_notes_again() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, unreadable) = flaky(tmp.path(), false);
    kept.install(fresh(tmp.path()).0).expect("installed");
    kept.answer("t1", &message("remember", json!({"text": "Waits"})), false)
        .expect("kept");
    kept.mark(&Stale::WITHDRAWN).expect("marked");
    set(&unreadable, true);
    let refused = recalled(&kept);
    assert!(!refused.contains("From the app"), "{refused}");

    set(&unreadable, false);
    let restarted = recalled(&queue(tmp.path()));
    assert!(
        restarted.contains("Waits") && !restarted.contains("From the app"),
        "{restarted}"
    );
    assert!(!shown(&kept).contains(&"From the app".to_string()));
}

/// A write is checked against the copy as it is, never against the queue replayed over it once more: an edit the app
/// left out (its note changed meanwhile) would otherwise apply again.
#[test]
fn a_write_is_checked_against_the_copy_without_replaying_the_queue_over_it() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let (copy, note) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    let write = |name: &str, arguments: Value| kept.answer("t1", &message(name, arguments), false).expect("kept");
    write("edit", json!({"id": note, "text": "B"}));
    // The person changed the note in the app meanwhile: the waiting edit no longer applies there.
    let mut changed = copy;
    changed.notes[0].text = "C".into();
    kept.install(changed).expect("installed");
    assert_eq!(shown(&kept), ["C"]);
    write("edit", json!({"id": note, "text": "From the app"}));
    write("remember", json!({"text": "New"}));
    assert_eq!(shown(&kept), ["From the app", "New"]);
}

/// A copy from the app cut off at its start, while the queue reads, leaves the copy as it was: the next `recall` does
/// not put the waiting changes on top of a copy that already shows them (#2341). Here that would apply the edit to
/// "B" again and skip the later edit back.
#[test]
fn a_copy_from_the_app_cut_off_at_its_start_shows_no_older_note_text() {
    let tmp = tempfile::tempdir().expect("a folder");
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let kept = queue_on(
        tmp.path(),
        Box::new(ChangeQueue::new(tmp.path().join("memory-queue.json"))),
        Arc::new(fakes::StopAfterMark(armed.clone())),
    );
    let (copy, note) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    let write = |name: &str, arguments: Value| kept.answer("t1", &message(name, arguments), false).expect("kept");
    write("edit", json!({"id": note, "text": "B"}));
    let mut changed = copy;
    changed.notes[0].text = "C".into();
    kept.install(changed.clone()).expect("installed");
    write("edit", json!({"id": note, "text": "From the app"}));
    assert_eq!(shown(&kept), ["From the app"]);

    set(&armed, true);
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| kept.install(changed)));
    let restarted = queue(tmp.path());
    let all = recalled(&restarted);
    assert!(all.contains("From the app"), "{all}");
    assert_eq!(shown(&restarted), ["From the app"]);
}

/// The host stopped after a push: a retry of that change after the restart is told it was kept, and the copy shows it.
#[test]
fn a_retry_after_a_crash_shows_its_change_before_it_is_told_kept() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, _) = flaky(tmp.path(), true);
    let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        kept.answer("t1", &write("op-1", true), false)
    }));
    assert!(crashed.is_err(), "the host stopped");

    let restarted = queue(tmp.path());
    let retry = restarted
        .answer("t1", &write("op-1", false), false)
        .expect("answered here");
    assert!(!result(&retry).1, "{retry}");
    assert_eq!(shown(&restarted), ["Use the VPN"]);
}

/// With an app connected, an edit is never sent ahead of a change the queue may hold: it is refused here.
#[test]
fn with_an_app_connected_a_queue_that_does_not_read_refuses_an_edit() {
    let tmp = tempfile::tempdir().expect("a folder");
    let (kept, unreadable) = flaky(tmp.path(), false);
    let (copy, note) = fresh(tmp.path());
    kept.install(copy).expect("installed");
    set(&unreadable, true);
    let edit = message("edit", json!({"id": note, "text": "Edited"}));
    let answer = kept.answer("t1", &edit, true).expect("answered here");
    assert!(result(&answer).1, "{answer}");
    // A new note names none that waits: it goes to the app.
    assert_eq!(
        kept.answer("t1", &message("remember", json!({"text": "New"})), true),
        None
    );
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
    // It says the notes come from the copy, as the session's own read of it does (#2186).
    assert_eq!(value["source"], "copy", "{recalled}");
    assert_eq!(value["notice"], nexus_workbench::memory::FROM_COPY, "{recalled}");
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

    let change = kept.next(None, |_| true).expect("read").expect("the write waits");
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
    let first = waiting.next(None, |_| true).expect("read").expect("a change");
    assert_eq!(waiting.next(Some(first.id), |_| true).expect("read"), None);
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
    kept.next(Some(change), |_| true).expect("the app took it");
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
    kept.next(Some(change), |_| true).expect("the app took it");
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

/// The changes a session kept wait for the app that holds it: another app of the person's, such as one with shared
/// memory off, takes only those of sessions no app holds, and cannot let go of the holder's.
#[test]
fn only_the_app_that_holds_a_session_takes_its_changes() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let held = kept
        .answer("t1", &message("remember", json!({"text": "For A"})), false)
        .expect("kept");
    assert!(!result(&held).1, "{held}");
    kept.answer("t2", &message("remember", json!({"text": "Anyone's"})), false)
        .expect("kept");
    let apps = crate::session_apps::SessionApps::default();
    apps.held("t1", "app-a");
    let takes = |app: &'static str| {
        let apps = apps.clone();
        move |session: &str| apps.takes(Some(app), session)
    };

    let other = kept.next(None, takes("app-b")).expect("read").expect("a change");
    assert_eq!(other.session, "t2");
    let changes = kept.queue.changes().expect("read");
    let for_a = changes.iter().find(|change| change.session == "t1").expect("A's").id;
    // The other app says it is done with the holder's change: that change stays.
    assert_eq!(
        kept.next(Some(for_a), takes("app-b"))
            .expect("read")
            .map(|change| change.session),
        Some("t2".into())
    );
    assert_eq!(kept.next(Some(other.id), takes("app-b")).expect("read"), None);

    let mine = kept.next(None, takes("app-a")).expect("read").expect("a change");
    assert_eq!((mine.session.as_str(), mine.id), ("t1", for_a));
}
