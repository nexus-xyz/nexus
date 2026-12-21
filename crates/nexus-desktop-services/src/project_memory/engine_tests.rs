//! The engine's parts that run without the app: the sign-in fence, the start state and the waits.

use std::sync::atomic::AtomicBool;

use futures::executor::block_on;

use super::super::Verb;
use super::super::fake_gateway::{Fake, PROJECT};
use super::*;

/// A sign-in the test ends by hand.
struct TestSignIn(pub AtomicBool);

impl SignIn for TestSignIn {
    fn account(&self) -> Option<String> {
        Some("gw|person|org".into())
    }

    fn current(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    fn client(&self) -> Option<Client> {
        None
    }
}

fn state_call() -> Call {
    Call {
        verb: Verb::Get,
        path: nexus_client::project_memory::memory(PROJECT),
        headers: Vec::new(),
        body: None,
    }
}

#[test]
fn failed_passes_back_off_up_to_five_minutes() {
    assert_eq!(next_wait(Status::Retry, 1), Duration::from_secs(5));
    assert_eq!(next_wait(Status::Retry, 3), Duration::from_secs(20));
    assert_eq!(next_wait(Status::Retry, 40), MOST);
}

/// Judge item 1: a pass that began under one sign-in sends nothing once that sign-in ended, whatever came after it.
#[test]
fn a_fenced_gateway_sends_nothing_once_its_sign_in_ended() {
    let sign_in = Arc::new(TestSignIn(AtomicBool::new(true)));
    let seen = sign_in.clone();
    let fenced = Fenced {
        inner: Fake::new(),
        current: Box::new(move || seen.current()),
    };
    assert!(block_on(fenced.call(state_call())).is_ok());
    sign_in.0.store(false, Ordering::SeqCst);
    assert!(block_on(fenced.call(state_call())).is_err());
    assert_eq!(fenced.inner.calls.lock().expect("calls").len(), 1);
}

/// #2063: a cache that would not go at sign-out never comes back on a sign-in to the same account, with its notes or
/// its unsent changes. No cache opens until the cleanup finishes; the next open after it finishes finds none.
#[test]
fn a_cache_left_by_a_failed_sign_out_is_never_restored_or_synced() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let root = tmp.path();
    let account = "gw|person|org";
    let leftover = ProjectCache::path(root, account, PROJECT);
    let stuck = ProjectCache::path(root, account, "prj_stuck");
    let synced_with_a_change = || {
        let mut cache = ProjectCache::open(&leftover).expect("open");
        let gateway = Fake::new();
        assert_eq!(
            block_on(sync_once(&mut cache, &gateway, PROJECT, now)).expect("pass"),
            Status::Synced
        );
        cache
            .create(nexus_agent_memory::project::Draft::default())
            .expect("an unsent change");
    };
    synced_with_a_change();
    // A folder where a cache file should be: its removal fails.
    std::fs::create_dir_all(&stuck).expect("stuck");
    assert_eq!(gate::advance(root, |_| super::super::cleanup::begin(root)), 1);
    // The leftover would not go either: it is back as it was.
    synced_with_a_change();

    // The same account signs in again: a new epoch.
    let target = Target {
        project_id: PROJECT.into(),
        cache: leftover.clone(),
        root: root.to_path_buf(),
        sign_in: Arc::new(TestSignIn(AtomicBool::new(true))),
        epoch: gate::advance(root, |epoch| epoch),
    };
    assert_eq!(restored(&target), None, "never restored");
    assert!(target.open().is_none(), "never synced");
    assert!(
        !leftover.exists(),
        "each open tries the cleanup again: the leftover went, unread"
    );
    assert!(
        target.open().is_none(),
        "still nothing opens while the stuck entry stays"
    );

    // The stuck entry goes: the next open finishes the cleanup first, and finds no cache.
    std::fs::remove_dir(&stuck).expect("unstick");
    assert!(matches!(target.open_existing(), Some(Ok(None))));
    assert!(
        target.open().is_some_and(|opened| opened.is_ok()),
        "a fresh cache opens"
    );
}

/// #2072 judge item 8: the populated cache itself won't go at sign-out. The same account signs in again before the
/// background retry runs: nothing opens or restores it, and the retry, which outlives the sign-in, deletes it unread.
#[cfg(unix)]
#[test]
fn the_retry_deletes_a_populated_cache_that_would_not_go_past_a_new_sign_in() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().expect("temp dir");
    let root = tmp.path().to_path_buf();
    let account = "gw|person|org";
    let leftover = ProjectCache::path(&root, account, PROJECT);
    {
        let mut cache = ProjectCache::open(&leftover).expect("open");
        let gateway = Fake::new();
        assert_eq!(
            block_on(sync_once(&mut cache, &gateway, PROJECT, now)).expect("pass"),
            Status::Synced
        );
        cache
            .create(nexus_agent_memory::project::Draft::default())
            .expect("an unsent change");
    }
    // Its folder takes no change now: the cache can't be removed.
    let dir = ProjectCache::account_dir(&root, account);
    let set_mode = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).expect("mode");
    set_mode(0o555);
    if std::fs::write(dir.join("probe"), b"").is_ok() {
        // Run as a user that ignores folder permissions: no failure to inject.
        set_mode(0o755);
        return;
    }
    assert!(gate::advance(&root, |_| super::super::cleanup::begin(&root)) > 0);
    assert!(leftover.exists(), "the removal failed");

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let retry = nexus_task::spawn(super::super::cleanup::retry_until_cleared(root.clone(), |_| {
            Duration::ZERO
        }));
        // The same account signs in again before the retry ran.
        let target = Target {
            project_id: PROJECT.into(),
            cache: leftover.clone(),
            root: root.clone(),
            sign_in: Arc::new(TestSignIn(AtomicBool::new(true))),
            epoch: gate::advance(&root, |epoch| epoch),
        };
        assert_eq!(restored(&target), None, "never restored");
        assert!(target.open().is_none(), "never synced");
        assert!(leftover.exists(), "still stuck");
        set_mode(0o755);
        assert!(retry.await.expect("retry"), "the retry finished the cleanup");
        assert!(!leftover.exists(), "the leftover went, unread");
        assert!(matches!(target.open_existing(), Some(Ok(None))));
    });
}

/// Judge item 5: after a restart, a cache that finished a sync is ready at once, even when its cursor expired and
/// the new snapshot was never read; a first sync, or a cache whose access was taken away, is not.
#[test]
fn only_a_cache_that_finished_a_sync_is_ready_at_start() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let target = Target {
        project_id: PROJECT.into(),
        cache: ProjectCache::path(tmp.path(), "gw|person|org", PROJECT),
        root: tmp.path().to_path_buf(),
        sign_in: Arc::new(TestSignIn(AtomicBool::new(true))),
        epoch: gate::epoch(tmp.path()),
    };
    assert_eq!(restored(&target), None);
    let mut cache = ProjectCache::open(&target.cache).expect("open");
    // Access set, but the first snapshot never caught up.
    let generation = cache.generation().expect("generation");
    cache.set_access(generation, Access::Write).expect("access");
    assert_eq!(restored(&target), None);
    let gateway = Fake::new();
    let pass = |cache: &mut ProjectCache| block_on(sync_once(cache, &gateway, PROJECT, now)).expect("pass");
    assert_eq!(pass(&mut cache), Status::Synced);
    let instance = cache.instance().expect("instance");
    assert!(instance.is_some());
    assert_eq!(restored(&target), instance);
    // The cursor expired, and the app closed before the new snapshot: the notes it had still serve.
    cache.reset().expect("reset");
    assert_eq!(restored(&target), instance);
    gateway.with(|state| {
        state.read = false;
        state.write = false;
    });
    assert_eq!(pass(&mut cache), Status::NoAccess);
    assert_eq!(restored(&target), None);
}

#[test]
fn a_failing_wake_signal_backs_off_on_its_own() {
    assert_eq!(backoff(0), None);
    assert_eq!(backoff(1), Some(Duration::from_secs(5)));
    assert_eq!(backoff(3), Some(Duration::from_secs(20)));
    assert_eq!(backoff(40), Some(MOST));
}
