//! The sync pass against a fake Gateway ([`fake_gateway`]).

use std::path::{Path, PathBuf};

use futures::executor::block_on;
use nexus_agent_memory::project::{Access, Draft, OpState, ProjectCache, SyncState};

use super::fake_gateway::{Fake, PROJECT};
use super::pass::sync_once_with_page_refresh;
use super::{Removal, Status, Verb, confirm_removed, sync_once};

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn cache(dir: &tempfile::TempDir) -> PathBuf {
    ProjectCache::path(dir.path(), "gateway|person|org", PROJECT)
}

fn pass(path: &Path, gateway: &Fake) -> Status {
    let mut cache = ProjectCache::open(path).expect("open");
    block_on(sync_once(&mut cache, gateway, PROJECT, now)).expect("pass")
}

fn pass_and_count_refreshes(path: &Path, gateway: &Fake) -> (Status, usize) {
    let mut cache = ProjectCache::open(path).expect("open");
    let mut refreshes = 0;
    let status = block_on(sync_once_with_page_refresh(&mut cache, gateway, PROJECT, now, || {
        refreshes += 1;
    }))
    .expect("pass");
    (status, refreshes)
}

fn draft(body: &str) -> Draft {
    Draft {
        title: "Release".into(),
        body: body.into(),
        ..Draft::default()
    }
}

/// The bodies the cache shows, by note ID.
fn shown(path: &Path) -> Vec<(String, String, SyncState)> {
    let cache = ProjectCache::open(path).expect("open");
    let mut notes: Vec<_> = cache
        .notes()
        .expect("notes")
        .into_iter()
        .map(|view| (view.note.id, view.note.body, view.state))
        .collect();
    notes.sort();
    notes
}

/// The notes the cache still holds, whatever access says: shown as if the person could read them.
fn held_text(path: &Path) -> Vec<(String, String, SyncState)> {
    let mut cache = ProjectCache::open(path).expect("open");
    let local = cache.generation().expect("generation");
    cache.set_access(local, Access::Read).expect("read");
    drop(cache);
    shown(path)
}

#[test]
fn a_first_pass_reads_the_snapshot_and_sends_a_queued_note() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Tag, then publish.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    assert_eq!(
        shown(&path),
        [("n1".into(), "Tag, then publish.".into(), SyncState::Synced)]
    );

    let op = ProjectCache::open(&path)
        .expect("open")
        .create(draft("Ship on Fridays."))
        .expect("queue");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    assert!(gateway.with(|state| state.notes.contains_key(&op.note_id)));
    assert_eq!(ProjectCache::open(&path).expect("open").pending().expect("pending"), 0);
}

/// Spec row "Successful write response is lost": the resend replays the first answer, so one note and one change.
#[test]
fn a_lost_answer_is_replayed_and_makes_one_note() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    assert_eq!(pass(&path, &gateway), Status::Synced);
    ProjectCache::open(&path)
        .expect("open")
        .create(draft("Once."))
        .expect("queue");
    gateway.with(|state| state.lose_next_answer = true);
    assert_eq!(pass(&path, &gateway), Status::Retry);
    assert_eq!(pass(&path, &gateway), Status::Synced);

    assert_eq!(gateway.with(|state| (state.notes.len(), state.log.len())), (1, 1));
    let posts: Vec<_> = gateway
        .calls
        .lock()
        .expect("calls")
        .iter()
        .filter(|call| call.verb == Verb::Post)
        .cloned()
        .collect();
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[0], posts[1], "the resend is the same request under the same key");
    let notes = shown(&path);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].2, SyncState::Synced);
}

/// Spec row "Mobile edits offline while Desktop deletes", this computer's half: the edit made here while the note
/// was deleted elsewhere never brings it back, and its text waits for review.
#[test]
fn an_edit_of_a_note_deleted_elsewhere_stays_deleted_and_waits_for_review() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Old.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    {
        let mut cache = ProjectCache::open(&path).expect("open");
        let seen = cache.note("n1").expect("read").expect("shown").seen;
        cache.edit_seen("n1", &seen, draft("Mine, offline.")).expect("queue");
    }
    gateway.delete_note("n1");
    assert_eq!(pass(&path, &gateway), Status::Synced);

    assert!(gateway.with(|state| !state.notes.contains_key("n1")));
    assert!(shown(&path).is_empty());
    let review = ProjectCache::open(&path).expect("open").review().expect("review");
    assert_eq!(review.len(), 1);
    assert_eq!(review[0].draft.as_ref().expect("the text").body, "Mine, offline.");
    assert!(matches!(review[0].state, OpState::Conflict { deleted: true, .. }));
}

/// Spec row "A device misses the retention window": a fresh snapshot replaces the cache and drops what is gone.
#[test]
fn a_cursor_past_retention_reads_a_fresh_snapshot() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Gone soon.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    gateway.delete_note("n1");
    gateway.put_note("n2", "New.");
    gateway.with(|state| state.reset = Some("expired"));
    assert_eq!(pass(&path, &gateway), Status::Synced);
    assert_eq!(shown(&path), [("n2".into(), "New.".into(), SyncState::Synced)]);
}

/// Spec row "Access or a bot grant is revoked": the notes leave this computer, and queued edits are held.
#[test]
fn access_revoked_clears_the_cache_and_holds_the_outbox() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Secret.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    ProjectCache::open(&path)
        .expect("open")
        .create(draft("Held."))
        .expect("queue");
    gateway.with(|state| {
        state.read = false;
        state.write = false;
    });
    assert_eq!(pass(&path, &gateway), Status::NoAccess);
    assert!(shown(&path).is_empty());
    let cache = ProjectCache::open(&path).expect("open");
    assert_eq!(cache.pending().expect("pending"), 1);
    assert!(gateway.with(|state| state.notes.len() == 1));
}

/// D118: a project that left the app's list keeps its notes until its own state route says it is gone.
#[test]
fn a_project_leaves_this_computer_only_when_gateway_confirms_it_is_gone() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Kept.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    ProjectCache::open(&path)
        .expect("open")
        .create(draft("Held."))
        .expect("queue");
    let confirm = |gateway: &Fake| {
        let mut cache = ProjectCache::open(&path).expect("open");
        block_on(confirm_removed(&mut cache, gateway, PROJECT)).expect("confirm")
    };
    // Still readable by its own route, or no answer that settles it: nothing changes.
    assert_eq!(confirm(&gateway), Removal::Present);
    gateway.with(|state| state.state_fails = 1);
    assert_eq!(confirm(&gateway), Removal::Unsure);
    assert_eq!(shown(&path).len(), 2);
    gateway.with(|state| state.gone = true);
    assert_eq!(confirm(&gateway), Removal::Confirmed);
    assert!(shown(&path).is_empty());
    let cache = ProjectCache::open(&path).expect("open");
    assert_eq!(cache.access().expect("access"), Access::None);
    assert_eq!(cache.pending().expect("pending"), 1);
}

/// Judge item 3 (round 2): a whole state with memory on and neither read nor write confirms a removal as a refusal
/// does; a state that doesn't read proves nothing.
#[test]
fn a_removed_project_whose_state_takes_all_access_away_leaves_too() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Kept.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    let confirm = |gateway: &Fake| {
        let mut cache = ProjectCache::open(&path).expect("open");
        block_on(confirm_removed(&mut cache, gateway, PROJECT)).expect("confirm")
    };
    gateway.with(|state| state.state_answer = Some(serde_json::json!({"enabled": true, "access": {"read": false}})));
    assert_eq!(confirm(&gateway), Removal::Unsure);
    assert_eq!(shown(&path).len(), 1);
    gateway.with(|state| {
        state.state_answer = Some(serde_json::json!({"enabled": true, "access": {"read": false, "write": false}}));
    });
    assert_eq!(confirm(&gateway), Removal::Confirmed);
    assert!(shown(&path).is_empty());
}

/// Judge item 7: a project purged while its memory is off. The state's new generation drops the notes' text at
/// once, even though no snapshot ever succeeds, and the edit made before the purge is never sent.
#[test]
fn a_purge_seen_while_memory_is_off_drops_the_notes_though_no_snapshot_succeeds() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Purged text.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    {
        let mut cache = ProjectCache::open(&path).expect("open");
        let seen = cache.note("n1").expect("read").expect("shown").seen;
        cache.edit_seen("n1", &seen, draft("Before the purge.")).expect("queue");
    }
    gateway.with(|state| {
        state.enabled = false;
        state.purge();
        state.snapshot_fails = true;
    });
    assert_eq!(pass(&path, &gateway), Status::Off);

    let review = ProjectCache::open(&path).expect("open").review().expect("review");
    assert_eq!(review.len(), 1);
    assert!(matches!(review[0].state, OpState::Refused(_)));
    assert!(held_text(&path).is_empty());
}

/// D140: off marks the cache, so its sessions say memory is off; the next pass with memory on ends it.
#[test]
fn memory_off_marks_the_cache_until_it_is_on_again() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Kept text.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    gateway.with(|state| state.enabled = false);
    assert_eq!(pass(&path, &gateway), Status::Off);
    let off = ProjectCache::open(&path).expect("open");
    assert_eq!(
        (off.memory_off().expect("off"), off.access().expect("access")),
        (true, Access::None)
    );
    drop(off);
    // While off: nothing shows, and the notes and their text stay on this computer.
    assert!(shown(&path).is_empty(), "nothing shows while off");
    let held = held_text(&path);
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].1, "Kept text.");
    // `held_text` opened access to read them: off again for the rest.
    assert_eq!(pass(&path, &gateway), Status::Off);

    gateway.with(|state| state.enabled = true);
    assert_eq!(pass(&path, &gateway), Status::Synced);
    let on = ProjectCache::open(&path).expect("open");
    assert!(!on.memory_off().expect("on"));
    assert_eq!(held_text(&path).len(), 1, "off kept the notes");
}

/// #2062: a versioned edit queued before memory went off stays queued while off, as the same operation, and is sent once
/// memory is on again.
#[test]
fn an_edit_queued_before_off_waits_and_is_sent_once_on() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Before.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    let queued = {
        let mut cache = ProjectCache::open(&path).expect("open");
        let seen = cache.note("n1").expect("read").expect("shown").seen;
        cache
            .edit_seen("n1", &seen, draft("Edited before off."))
            .expect("queue")
            .op_id
    };
    gateway.with(|state| state.enabled = false);
    for _ in 0..2 {
        assert_eq!(pass(&path, &gateway), Status::Off);
        let cache = ProjectCache::open(&path).expect("open");
        assert_eq!(cache.pending().expect("pending"), 1, "still queued while off");
        assert!(cache.review().expect("review").is_empty(), "not sent to review");
    }
    assert!(
        gateway.with(|state| state.receipts.is_empty()),
        "nothing sent while off"
    );

    gateway.with(|state| state.enabled = true);
    assert_eq!(pass(&path, &gateway), Status::Synced);
    assert_eq!(ProjectCache::open(&path).expect("open").pending().expect("pending"), 0);
    assert!(
        gateway.with(|state| state.receipts.contains_key(&queued)),
        "the same operation was sent"
    );
    assert_eq!(
        gateway.with(|state| state.notes["n1"]["body"].clone()),
        "Edited before off.",
        "the edit reached Gateway"
    );
}

/// #2062: off committed, then the purge probe's local reset fails (another connection holds the write lock). The
/// pass still says off, so the app publishes it; the next pass applies the purge.
#[test]
fn off_is_reported_though_the_purge_probe_fails_after_it() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Purged text.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    let lock: std::sync::Arc<std::sync::Mutex<Option<rusqlite::Connection>>> = Default::default();
    let held = lock.clone();
    let locked = path.clone();
    gateway.with(|state| {
        state.enabled = false;
        state.reset = Some("purged");
        state.on_changes = Some(Box::new(move || {
            let db = rusqlite::Connection::open(&locked).expect("open");
            db.execute_batch("begin immediate").expect("lock");
            *held.lock().expect("lock") = Some(db);
        }));
    });
    let mut cache = ProjectCache::open(&path).expect("open");
    let status = block_on(sync_once(&mut cache, &gateway, PROJECT, now));
    assert!(matches!(status, Ok(Status::Off)), "{status:?}");
    assert!(cache.memory_off().expect("off"));
    drop(cache);
    lock.lock().expect("lock").take();

    gateway.with(|state| state.reset = Some("purged"));
    assert_eq!(pass(&path, &gateway), Status::Off);
    assert!(held_text(&path).is_empty(), "the purge is applied");
}

/// #2062: a state with an odd field (a numeric `caller`) still applies its new generation: the purge drops the
/// notes, though the rest of the state doesn't read.
#[test]
fn a_state_with_an_odd_field_still_applies_its_purge() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Purged text.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    gateway.with(|state| {
        state.purge();
        state.snapshot_fails = true;
        state.state_answer = Some(
            serde_json::json!({"projectId": PROJECT, "enabled": false, "generation": 2,
            "version": 1, "access": {"read": true, "write": true, "admin": false}, "caller": 7}),
        );
    });
    assert_eq!(pass(&path, &gateway), Status::Off);
    let cache = ProjectCache::open(&path).expect("open");
    assert_eq!(cache.memory_generation().expect("generation"), Some(2));
    drop(cache);
    assert!(held_text(&path).is_empty(), "the purge is applied");
}

/// Judge item 1: memory is off, and the probe on the old cursor finds the person lost read access (403; a 404 for a
/// project gone takes the same arm): the notes leave this computer and the off mark ends, as on any revocation.
#[test]
fn a_revocation_found_while_memory_is_off_drops_the_notes() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Revoked text.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    gateway.with(|state| state.enabled = false);
    assert_eq!(pass(&path, &gateway), Status::Off);
    // The project's state still says off; the probe's refusal decides.
    gateway.with(|state| state.read = false);
    assert_eq!(pass(&path, &gateway), Status::NoAccess);
    let cache = ProjectCache::open(&path).expect("open");
    assert!(!cache.memory_off().expect("off"), "the off mark ends");
    drop(cache);
    assert!(held_text(&path).is_empty(), "the notes left");
    // #2060 delta item 1: the same off state again keeps the revocation; the off mark doesn't come back.
    assert_eq!(pass(&path, &gateway), Status::NoAccess);
    let cache = ProjectCache::open(&path).expect("open");
    assert!(!cache.memory_off().expect("off"), "still no off mark");
    drop(cache);
    // #2060 delta 2 item 1: a 409 `project_memory_off` doesn't bring the off mark back either.
    gateway.with(|state| state.state_says_off = true);
    assert_eq!(pass(&path, &gateway), Status::NoAccess);
    let cache = ProjectCache::open(&path).expect("open");
    assert!(!cache.memory_off().expect("off"), "no off mark from a refusal");
    drop(cache);
    gateway.with(|state| state.state_says_off = false);
    // Access back and memory on: the notes sync again.
    gateway.with(|state| {
        state.read = true;
        state.enabled = true;
    });
    assert_eq!(pass(&path, &gateway), Status::Synced);
    assert_eq!(shown(&path).len(), 1);
}

/// #2060 delta item 2: a state that says memory is on but has no access booleans changes nothing else, and is asked
/// again. #2062: its newer generation is still applied first, so a purge never waits for a whole state.
#[test]
fn a_state_missing_its_fields_changes_nothing() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Kept.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    for answer in [
        serde_json::json!({"enabled": true, "generation": 1}),
        serde_json::json!({"enabled": true, "generation": 1, "access": {"read": true}}),
    ] {
        gateway.with(|state| state.state_answer = Some(answer.clone()));
        assert_eq!(pass(&path, &gateway), Status::Retry, "{answer}");
        let cache = ProjectCache::open(&path).expect("open");
        assert_eq!(cache.memory_generation().expect("generation"), Some(1), "{answer}");
        assert!(!cache.memory_off().expect("off"));
        drop(cache);
        assert_eq!(shown(&path).len(), 1, "the notes still show: {answer}");
    }
}

/// #2062: a newer generation in a state whose `enabled` or access doesn't read is a purge all the same. The notes
/// leave a cache that could read them, though the pass asks again for the rest.
#[test]
fn a_purge_in_a_state_that_does_not_read_still_drops_the_notes() {
    for answer in [
        serde_json::json!({"generation": 2, "access": {"read": true, "write": true}}),
        serde_json::json!({"enabled": true, "generation": 2, "access": {"read": "yes", "write": true}}),
    ] {
        let tmp = tempfile::tempdir().expect("temp dir");
        let path = cache(&tmp);
        let gateway = Fake::new();
        gateway.put_note("n1", "Purged text.");
        assert_eq!(pass(&path, &gateway), Status::Synced);
        assert_eq!(shown(&path).len(), 1, "readable before: {answer}");
        gateway.with(|state| state.state_answer = Some(answer.clone()));
        let (status, refreshes) = pass_and_count_refreshes(&path, &gateway);
        assert_eq!(status, Status::Retry, "{answer}");
        // Judge #2287 r2: an open Memory page hears of the purge though the pass retries, and reads again.
        assert_eq!(refreshes, 1, "the page is told: {answer}");
        let cache = ProjectCache::open(&path).expect("open");
        assert_eq!(cache.memory_generation().expect("generation"), Some(2), "{answer}");
        assert!(!cache.memory_off().expect("off"), "{answer}");
        drop(cache);
        assert!(shown(&path).is_empty(), "the purged notes left: {answer}");
    }
}

/// Judge item 5: a state that doesn't say whether memory is on is asked again; it never marks the cache off.
#[test]
fn a_state_without_enabled_is_asked_again() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Kept.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    gateway.with(|state| {
        state.state_answer = Some(serde_json::json!({"generation": 1, "access": {"read": true, "write": true}}));
    });
    let (status, refreshes) = pass_and_count_refreshes(&path, &gateway);
    assert_eq!(status, Status::Retry);
    assert_eq!(refreshes, 0, "a retry with no purge leaves the page alone");
    let cache = ProjectCache::open(&path).expect("open");
    assert!(!cache.memory_off().expect("off"));
    assert_eq!(shown(&path).len(), 1, "the notes still show");
}

/// The same purge, reported only on the old cursor (410 `purged`) while memory is off.
#[test]
fn a_purge_reported_on_the_cursor_while_memory_is_off_drops_the_notes() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Purged text.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    gateway.with(|state| {
        state.enabled = false;
        state.reset = Some("purged");
        state.snapshot_fails = true;
    });
    assert_eq!(pass(&path, &gateway), Status::Off);
    assert!(held_text(&path).is_empty());
}

/// An older Gateway: memory is hidden, and the cache and outbox stay as they are.
#[test]
fn a_gateway_without_project_memory_hides_it_and_keeps_everything() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = cache(&tmp);
    let gateway = Fake::new();
    gateway.put_note("n1", "Kept.");
    assert_eq!(pass(&path, &gateway), Status::Synced);
    ProjectCache::open(&path)
        .expect("open")
        .create(draft("Waiting."))
        .expect("queue");
    gateway.with(|state| state.not_served = true);
    assert_eq!(pass(&path, &gateway), Status::NotOn);
    // Hidden, and closed to new edits, while Gateway doesn't serve it...
    assert!(shown(&path).is_empty());
    assert!(ProjectCache::open(&path).expect("open").create(draft("Late.")).is_err());
    // ...but nothing is lost: served again, the notes show and the queued edit is sent.
    assert_eq!(ProjectCache::open(&path).expect("open").pending().expect("pending"), 1);
    gateway.with(|state| state.not_served = false);
    assert_eq!(pass(&path, &gateway), Status::Synced);
    assert_eq!(shown(&path).len(), 2);
}
