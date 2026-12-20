use std::path::{Path, PathBuf};

use nexus_agent_memory::project::{Access, Draft, OpState, Outcome, ProjectCache, ProjectNote};

use super::project_notes::{ReviewRow, Settle, load, settle};

fn note(id: &str, revision: i64, body: &str) -> ProjectNote {
    ProjectNote {
        id: id.into(),
        revision,
        title: format!("Note {id}"),
        body: body.into(),
        tags: Vec::new(),
        created_at: String::new(),
        updated_at: String::new(),
        created_by: None,
        updated_by: None,
    }
}

fn draft(body: &str) -> Draft {
    Draft {
        title: "My edit".into(),
        body: body.into(),
        tags: Vec::new(),
        import_source: None,
    }
}

/// A cache synced to notes `a` and `b` at revision 1, with an edit of each that Gateway refused: `a` changed
/// elsewhere (now at revision 2), and `b` deleted elsewhere.
fn cache_with_review(dir: &Path) -> PathBuf {
    let path = ProjectCache::path(dir, "gateway|person|org", "prj_1");
    let mut cache = ProjectCache::open(&path).expect("open");
    let generation = cache.generation().expect("generation");
    cache.set_access(generation, Access::Write).expect("access");
    cache.observe_memory_generation(1).expect("memory generation");
    cache
        .apply_snapshot_then_changes(generation, &[note("a", 1, "a1"), note("b", 1, "b1")], &[], "c0")
        .expect("sync");
    cache.edit("a", draft("mine for a")).expect("edit a");
    cache.edit("b", draft("mine for b")).expect("edit b");
    for op in cache.claim_next().expect("claim") {
        let outcome = if op.note_id == "a" {
            Outcome::Conflict {
                revision: Some(2),
                deleted: false,
            }
        } else {
            Outcome::Conflict {
                revision: Some(2),
                deleted: true,
            }
        };
        cache.settle(generation, &op.op_id, outcome).expect("settle");
    }
    assert!(
        cache
            .review()
            .expect("review")
            .iter()
            .all(|op| op.state != OpState::Pending)
    );
    path
}

fn row<'a>(rows: &'a [ReviewRow], why: &str) -> &'a ReviewRow {
    rows.iter().find(|row| row.why == why).expect("a review row")
}

#[test]
fn an_edit_in_review_offers_what_can_still_happen_to_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = cache_with_review(dir.path());
    let project = load("Atlas".into(), path.clone()).expect("read").expect("a cache");
    assert_eq!(project.review.len(), 2);

    // Changed elsewhere: the note is still there, so the edit can be kept on top of what the page showed.
    let changed = row(&project.review, "Changed elsewhere since this edit.");
    assert_eq!((changed.keep, changed.save_as_new), (true, false));
    // Deleted elsewhere: nothing to keep it on; its text saves as a new note.
    let deleted = row(&project.review, "Deleted elsewhere since this edit.");
    assert_eq!((deleted.keep, deleted.save_as_new), (false, true));

    let kept = settle(&path, &changed.op_id, changed.shown, Settle::KeepMine).expect("keep");
    assert_eq!(kept, "Your edit is queued again.");
    let saved = settle(&path, &deleted.op_id, deleted.shown, Settle::SaveAsNew).expect("save as new");
    assert!(saved.starts_with("Saved as a new note"));

    let cache = ProjectCache::open(&path).expect("reopen");
    assert!(cache.review().expect("review").is_empty());
    assert_eq!(cache.pending().expect("pending"), 2);
}

#[test]
fn keeping_an_edit_on_a_version_the_page_never_showed_does_not_send_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = cache_with_review(dir.path());
    let project = load("Atlas".into(), path.clone()).expect("read").expect("a cache");
    let changed = row(&project.review, "Changed elsewhere since this edit.");
    // Another change arrives after the page read the note: Keep mine names the revision shown, so it doesn't
    // overwrite the newer one.
    let mut cache = ProjectCache::open(&path).expect("open");
    let generation = cache.generation().expect("generation");
    cache
        .apply_changes(
            generation,
            "c0",
            &[nexus_agent_memory::project::Change::Upsert {
                note: Box::new(note("a", 3, "a3")),
            }],
            "c1",
        )
        .expect("a newer change");
    drop(cache);
    let _ = settle(&path, &changed.op_id, changed.shown, Settle::KeepMine).expect("keep");
    let cache = ProjectCache::open(&path).expect("reopen");
    let sent = {
        let mut cache = cache;
        cache.claim_next().expect("claim")
    };
    assert!(
        sent.iter().all(|op| op.base_revision != Some(3)),
        "never sent on top of a version the person didn't see"
    );
}
