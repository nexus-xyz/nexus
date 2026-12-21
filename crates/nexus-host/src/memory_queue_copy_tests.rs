//! The notes' copy ([`super::copy`]): rebuilt from the app's copy and the queue, through crashes and failed reads.

use std::sync::Arc;

use nexus_agent_memory::{ChangeQueue, CloudNotes, QueuedChange, tools};
use serde_json::json;

use super::UNKNOWN_RETRY;
use super::fakes;
use super::ports::Files;
use super::tests::{fresh, message, queue, queue_on, result, shown, write};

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

/// The notes the app ends with once it takes every waiting change, oldest first.
fn replayed(copy: &CloudNotes, changes: &ChangeQueue) -> Vec<String> {
    let notes = copy.clone().with_queued(&changes.changes().expect("read")).notes;
    let mut texts: Vec<String> = notes.into_iter().map(|note| note.text).collect();
    texts.sort();
    texts
}

#[test]
fn an_edit_after_a_copy_that_missed_the_queue_is_one_the_app_takes() {
    let tmp = tempfile::tempdir().expect("a folder");
    let changes = Arc::new(fakes::FlakyChanges::new(tmp.path().join("memory-queue.json")));
    let kept = queue_on(tmp.path(), Box::new(changes.clone()), Arc::new(Files));
    let (copy, note) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    let edit = |text: &str| message("edit", json!({"id": note, "text": text}));
    kept.answer("t1", &edit("Second"), false).expect("kept here");

    // A fresh copy arrives while the queue does not read: the copy shows the app's note alone.
    changes.fail();
    kept.install(copy.clone()).expect("installed");
    changes.read_again();

    // The next edit builds on the waiting one, so the app takes both and ends with it.
    let third = kept.answer("t1", &edit("Third"), false).expect("kept here");
    assert!(!result(&third).1, "{third}");
    assert_eq!(replayed(&copy, &changes.inner), ["Third"]);
    assert_eq!(shown(&kept), ["Third"]);
}

#[test]
fn a_copy_rebuilt_twice_shows_what_the_app_will_have() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let (copy, note) = fresh(tmp.path());
    // Two edits wait: the older one was made over a version the app never had.
    let mut other = copy.notes.clone();
    other[0].text = "Second".into();
    let edit = |text: &str, notes: &[nexus_agent_memory::Entry]| {
        QueuedChange::from_call("edit", &json!({"id": note, "text": text}), notes, None, ("codex", "t1"))
            .expect("a change")
    };
    let queue_file = ChangeQueue::new(tmp.path().join("memory-queue.json"));
    queue_file.push(edit("Third", &other)).expect("queued");
    queue_file.push(edit("Second", &copy.notes)).expect("queued");

    kept.install(copy.clone()).expect("installed");
    assert_eq!(replayed(&copy, &queue_file), ["Second"]);
    assert_eq!(shown(&kept), ["Second"]);
    kept.repair().expect("repaired");
    kept.repair().expect("repaired");
    assert_eq!(shown(&kept), ["Second"]);
}

#[test]
fn a_change_hidden_by_a_failed_read_shows_at_the_next_recall() {
    let tmp = tempfile::tempdir().expect("a folder");
    let changes = Arc::new(fakes::FlakyChanges::new(tmp.path().join("memory-queue.json")));
    let kept = queue_on(tmp.path(), Box::new(changes.clone()), Arc::new(Files));
    let (copy, _) = fresh(tmp.path());
    kept.install(copy.clone()).expect("installed");
    let first = kept.answer("t1", &write("op-1", true), false).expect("kept here");
    changes.fail();
    kept.install(copy).expect("installed");
    assert_eq!(shown(&kept), ["From the app"]);
    changes.read_again();

    // No write and no restart: the agent's recall shows the change.
    let recalled = kept.recall("t1", &message("recall", json!({})));
    assert!(recalled.to_string().contains("Use the VPN"), "{recalled}");
    assert_eq!(shown(&kept), ["From the app", "Use the VPN"]);
    // And so does a retry.
    changes.fail();
    kept.install(fresh(tmp.path()).0).expect("installed");
    changes.read_again();
    let retry = kept.answer("t1", &write("op-1", false), false).expect("answered here");
    assert_eq!(result(&retry), result(&first));
    assert!(shown(&kept).contains(&"Use the VPN".to_string()), "{:?}", shown(&kept));
}

#[test]
fn a_crash_that_erased_the_copy_loses_no_waiting_edit() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let (copy, note) = fresh(tmp.path());
    kept.install(copy).expect("installed");
    kept.answer("t1", &message("edit", json!({"id": note, "text": "Edited"})), false)
        .expect("kept here");

    // The machine stopped while the copy was rewritten, after its old notes went.
    kept.copy.remove_copy().expect("erased");
    let again = queue(tmp.path());
    again.repair().expect("repaired");
    assert_eq!(shown(&again), ["Edited"]);
}

#[test]
fn a_change_the_app_took_still_shows_until_its_next_copy() {
    let tmp = tempfile::tempdir().expect("a folder");
    let kept = queue(tmp.path());
    let (copy, _) = fresh(tmp.path());
    kept.install(copy).expect("installed");
    kept.answer("t1", &message("remember", json!({"text": "Waits"})), false)
        .expect("kept here");
    let taken = kept.next(None).expect("read").expect("a change");
    assert_eq!(kept.next(Some(taken.id)).expect("read"), None);

    // The app has it now; its copy here is older. A rebuild still shows it.
    kept.repair().expect("repaired");
    assert_eq!(shown(&kept), ["From the app", "Waits"]);
}
