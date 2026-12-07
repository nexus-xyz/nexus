//! One archive on every device: a synced session archived here is archived in Gateway, and one archived elsewhere is
//! archived here.
use super::*;
use crate::ThreadPatch;

const THREAD: &str = "thread-archive";

fn archive(f: &Fixture, archived: bool) {
    f.wb.update(
        THREAD,
        ThreadPatch {
            archived: Some(archived),
            ..Default::default()
        },
    )
    .expect("archive");
}

fn archived_here(f: &Fixture) -> bool {
    f.wb.record(THREAD).expect("thread").summary.archived
}

/// A synced session that Gateway lists as not archived, and has been compared once.
fn synced() -> (Fixture, String) {
    let f = Fixture::new();
    f.thread(THREAD);
    let sync_id = f.target(THREAD).sync_id;
    *f.backend.archives.lock().expect("archives") = Some(HashMap::from([(sync_id.clone(), false)]));
    (f, sync_id)
}

fn there(f: &Fixture, sync_id: &str) -> Option<bool> {
    f.backend
        .archives
        .lock()
        .expect("archives")
        .as_ref()
        .and_then(|archives| archives.get(sync_id).copied())
}

#[tokio::test]
async fn a_session_archived_here_is_archived_in_gateway_and_brought_back_there_too() {
    let (f, sync_id) = synced();
    assert_eq!(f.wb.sync_archives_once().await, 0, "both sides agree: nothing to do");
    assert!(f.backend.archive_calls.lock().expect("calls").is_empty());

    archive(&f, true);
    assert_eq!(f.wb.sync_archives_once().await, 1);
    assert_eq!(there(&f, &sync_id), Some(true));
    assert_eq!(f.wb.sync_archives_once().await, 0, "agreed: no second call");

    archive(&f, false);
    assert_eq!(f.wb.sync_archives_once().await, 1);
    assert_eq!(there(&f, &sync_id), Some(false));
    assert_eq!(
        *f.backend.archive_calls.lock().expect("calls"),
        vec![(sync_id.clone(), true), (sync_id, false)]
    );
}

#[tokio::test]
async fn a_session_archived_elsewhere_is_archived_here_and_brought_back_here_too() {
    let (f, sync_id) = synced();
    f.wb.sync_archives_once().await;

    f.backend
        .archives
        .lock()
        .expect("archives")
        .as_mut()
        .expect("listed")
        .insert(sync_id.clone(), true);
    assert_eq!(f.wb.sync_archives_once().await, 1);
    assert!(archived_here(&f));

    f.backend
        .archives
        .lock()
        .expect("archives")
        .as_mut()
        .expect("listed")
        .insert(sync_id, false);
    assert_eq!(f.wb.sync_archives_once().await, 1);
    assert!(!archived_here(&f));
    assert!(
        f.backend.archive_calls.lock().expect("calls").is_empty(),
        "a pull never pushes back"
    );
}

#[tokio::test]
async fn before_a_first_comparison_an_archive_on_either_side_wins() {
    let (f, sync_id) = synced();
    archive(&f, true);
    assert_eq!(f.wb.sync_archives_once().await, 1);
    assert_eq!(there(&f, &sync_id), Some(true), "archived here before: archived there");
}

#[tokio::test]
async fn a_failed_archive_call_is_tried_again_at_the_next_comparison() {
    let (f, sync_id) = synced();
    f.wb.sync_archives_once().await;
    archive(&f, true);
    f.backend.archive_failure.store(true, Ordering::SeqCst);
    assert_eq!(f.wb.sync_archives_once().await, 0);
    assert_eq!(there(&f, &sync_id), Some(false));
    assert_eq!(f.wb.sync_archives_once().await, 1);
    assert_eq!(there(&f, &sync_id), Some(true));
}

#[tokio::test]
async fn an_older_gateway_or_an_unlisted_session_changes_nothing() {
    let (f, sync_id) = synced();
    f.wb.sync_archives_once().await;
    archive(&f, true);

    // A Gateway before archives does not say: nothing moves, either way.
    *f.backend.archives.lock().expect("archives") = None;
    assert_eq!(f.wb.sync_archives_once().await, 0);
    // Gateway does not list it (deleted there): it is not read as brought back.
    *f.backend.archives.lock().expect("archives") = Some(HashMap::new());
    assert_eq!(f.wb.sync_archives_once().await, 0);
    assert!(archived_here(&f));
    assert!(f.backend.archive_calls.lock().expect("calls").is_empty());

    // Listed again: the archive made here meanwhile goes out.
    *f.backend.archives.lock().expect("archives") = Some(HashMap::from([(sync_id.clone(), false)]));
    assert_eq!(f.wb.sync_archives_once().await, 1);
    assert_eq!(there(&f, &sync_id), Some(true));
}

#[tokio::test]
async fn no_archive_moves_when_the_local_cache_is_off_or_sync_is_signed_out() {
    let (f, _) = synced();
    f.wb.sync_archives_once().await;
    archive(&f, true);
    f.backend.allowed.store(false, Ordering::SeqCst);
    assert_eq!(f.wb.sync_archives_once().await, 0);
    f.backend.allowed.store(true, Ordering::SeqCst);
    *f.host.0.lock().expect("backend") = None;
    assert_eq!(f.wb.sync_archives_once().await, 0);
    assert!(f.backend.archive_calls.lock().expect("calls").is_empty());
}
