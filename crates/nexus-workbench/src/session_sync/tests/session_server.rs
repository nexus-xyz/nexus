//! Sessions the session server holds. In an organization that is not end-to-end, sealed sync goes on beside it with
//! usage only, except for a team session. An end-to-end organization, or one Gateway has not named, keeps sealed sync.
use super::*;

/// Whether every event Gateway stored for `sync_id` is sealed.
fn sealed(f: &Fixture, sync_id: &str) -> Vec<bool> {
    let server = f.backend.server.lock().expect("server");
    server.logs[sync_id]
        .iter()
        .map(|event| event.sealed.is_some())
        .collect()
}

#[tokio::test]
async fn only_an_organization_that_is_not_end_to_end_uploads_usage_only() {
    for (end_to_end, sealed_content) in [(None, true), (Some(true), true), (Some(false), false)] {
        let f = Fixture::new();
        f.thread("a");
        f.event("a", "one");
        if let Some(end_to_end) = end_to_end {
            f.wb.set_end_to_end_org(&f.backend.identity, end_to_end);
        }
        let report = f.wb.sync_sessions_once().await;
        assert!(report.failures.is_empty(), "{end_to_end:?}: {report:?}");
        assert_eq!(
            report.confirmed_events, 1,
            "{end_to_end:?}: usage still reaches Gateway"
        );
        assert_eq!(
            sealed(&f, &f.target("a").sync_id),
            vec![sealed_content],
            "{end_to_end:?}"
        );
        let keys = f.backend.key_calls.load(Ordering::SeqCst);
        assert_eq!(
            keys > 0,
            sealed_content,
            "{end_to_end:?}: a key only with sealed content"
        );
    }
}

#[tokio::test]
async fn a_team_session_keeps_sealed_content_where_the_organization_is_not_end_to_end() {
    let f = Fixture::new();
    f.thread("a");
    f.event("a", "one");
    f.wb.set_end_to_end_org(&f.backend.identity, false);
    f.backend.team.store(true, Ordering::SeqCst);
    assert_eq!(f.wb.sync_sessions_once().await.confirmed_events, 1);
    assert_eq!(sealed(&f, &f.target("a").sync_id), vec![true]);
}

#[tokio::test]
async fn sealed_rows_staged_before_the_session_server_took_the_thread_go_as_usage_only() {
    let f = Fixture::new();
    f.thread("a");
    f.event("a", "one");
    // The upload fails before Gateway stores it: the sealed batch stays staged.
    f.backend.fault(Fault::Before);
    f.wb.sync_sessions_once().await;
    assert!(f.wb.store().sync_pending("a").expect("outbox").is_some());

    f.wb.set_end_to_end_org(&f.backend.identity, false);
    f.ready();
    let report = f.wb.sync_sessions_once().await;
    assert!(report.failures.is_empty(), "{report:?}");
    assert_eq!(report.confirmed_events, 1);
    assert_eq!(sealed(&f, &f.target("a").sync_id), vec![false]);
}

#[tokio::test]
async fn no_key_moves_where_the_organization_is_not_end_to_end() {
    let f = Fixture::new();
    f.thread("a");
    f.event("a", "one");
    assert_eq!(f.wb.sync_sessions_once().await.confirmed_events, 1, "sealed first");
    let sync_id = f.target("a").sync_id;
    *f.backend.forwardable.lock().expect("plan") = vec![sync_id.clone()];
    *f.backend.lacking.lock().expect("lacking") = vec![sync_id];
    f.backend.gained.store(1, Ordering::SeqCst);
    f.wb.set_end_to_end_org(&f.backend.identity, false);
    f.ready();
    let keys = f.backend.key_calls.load(Ordering::SeqCst);

    f.wb.sync_sessions_once().await;
    f.wb.forward_keys_once().await;
    assert_eq!(
        f.backend.key_calls.load(Ordering::SeqCst),
        keys,
        "no backfill and no key wave"
    );
    assert_eq!(f.backend.plans.load(Ordering::SeqCst), 0, "no forwarding");
    let device = ApprovalDevice {
        id: "dev_phone".into(),
        encryption_key: "e".into(),
        signing_key: "s".into(),
    };
    assert!(f.wb.approval_keys(device).await.is_none(), "an approval carries no key");
}

#[tokio::test]
async fn a_held_session_comes_back_whole_when_gateway_refuses() {
    let f = Fixture::new();
    f.thread("a");
    f.event("a", "one");
    assert_eq!(f.wb.sync_sessions_once().await.confirmed_events, 1, "sealed first");
    let old = f.target("a").sync_id;
    f.backend.controls.store(true, Ordering::SeqCst);
    f.backend.gateway_trust.store(true, Ordering::SeqCst);
    f.wb.answer_remote_control(true, Some(crate::now_ms())).expect("yes");
    let identity = f.backend.identity.clone();
    f.wb.store().keep_served(&identity, &old, "a").expect("kept");
    f.backend.delete(&old).await.expect("sealed copy gone");
    f.wb.store().mark_sealed_deleted(&identity, &old).expect("marked");

    // An end-to-end org: Gateway refuses the socket, and the session seals again, whole, under a new id.
    let refused = crate::device_link::serve::tagged(&identity, "refused:end_to_end_org");
    f.wb.store()
        .set_link_setting(crate::device_link::serve::STATE_KEY, &refused)
        .expect("refused");
    f.ready();
    assert_eq!(f.wb.sync_sessions_once().await.confirmed_events, 1);
    assert_ne!(f.target("a").sync_id, old);
    assert!(f.wb.store().kept(&identity).expect("kept").is_empty());
}

#[tokio::test]
async fn a_session_bound_again_deletes_its_old_server_copy_until_gateway_takes_it() {
    let f = Fixture::new();
    f.thread("a");
    f.thread("b");
    let identity = f.backend.identity.clone();
    let (a, b) = (f.target("a").sync_id, f.target("b").sync_id);
    for (sync_id, local) in [(&a, "a"), (&b, "b")] {
        f.wb.store().keep_served(&identity, sync_id, local).expect("kept");
    }
    // Only "a" lost its sealed copy, so only "a" binds again under a new id.
    f.wb.store().mark_sealed_deleted(&identity, &a).expect("marked");
    assert_eq!(f.wb.store().release_served(&identity).expect("released"), 2);
    assert_ne!(f.target("a").sync_id, a);
    assert_eq!(f.target("b").sync_id, b);

    // Gateway fails once: the old copy stays listed, and the next pass deletes it.
    let wb = &f.wb;
    f.backend.fail_served_deletes.store(true, Ordering::SeqCst);
    assert_eq!(wb.delete_old_server_copies(f.backend.as_ref(), "computer").await, 1);
    f.backend.fail_served_deletes.store(false, Ordering::SeqCst);
    assert_eq!(wb.delete_old_server_copies(f.backend.as_ref(), "computer").await, 0);
    assert_eq!(wb.delete_old_server_copies(f.backend.as_ref(), "computer").await, 0);
    let asked = f.backend.served_deletes.lock().expect("served deletes").clone();
    assert_eq!(asked, vec![format!("computer/{a}"), format!("computer/{a}")]);
}

#[tokio::test]
async fn turning_remote_control_off_gives_held_sessions_back_to_sealed_sync() {
    let f = Fixture::new();
    f.thread("a");
    f.event("a", "one");
    f.backend.controls.store(true, Ordering::SeqCst);
    f.backend.gateway_trust.store(true, Ordering::SeqCst);
    f.wb.answer_remote_control(true, Some(crate::now_ms())).expect("yes");
    let identity = f.backend.identity.clone();
    let sync_id = f.target("a").sync_id;
    f.wb.store().keep_served(&identity, &sync_id, "a").expect("kept");
    assert_eq!(f.wb.sync_sessions_once().await.confirmed_events, 1);

    // Its sealed copy was never deleted, so it goes on under the same id.
    f.wb.set_code_control(false).expect("off");
    f.event("a", "two");
    f.ready();
    assert_eq!(f.wb.sync_sessions_once().await.confirmed_events, 1);
    assert_eq!(f.target("a").sync_id, sync_id);
    assert!(f.wb.store().kept(&identity).expect("kept").is_empty());
}

#[tokio::test]
async fn a_queued_sealed_upload_skips_a_session_whose_sealed_copy_went_meanwhile() {
    let f = Fixture::new();
    f.thread("a");
    f.event("a", "one");
    let identity = f.backend.identity.clone();
    let target = f.target("a");
    // A pass chose the session; an older version of the session server deleted its sealed copy before it ran.
    f.wb.store().keep_served(&identity, &target.sync_id, "a").expect("kept");
    f.wb.store()
        .mark_sealed_deleted(&identity, &target.sync_id)
        .expect("marked");
    let attempts = f.backend.attempts().len();
    let sent = f.wb.sync_thread(f.backend.as_ref(), &target).await;
    assert_eq!(sent.ok(), Some(0));
    assert_eq!(f.backend.attempts().len(), attempts, "no sealed upload");
}
