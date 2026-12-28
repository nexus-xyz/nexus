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
    assert!(!matches!(target.open(), Some(Ok(_))), "never synced");
    // Each open asks for the sweep again: the leftover goes, unread.
    wait_until(|| !leftover.exists());
    assert!(
        !matches!(target.open(), Some(Ok(_))),
        "still nothing opens while the stuck entry stays"
    );

    // The stuck entry goes: the sweep ends the cleanup, and the next open finds no cache.
    std::fs::remove_dir(&stuck).expect("unstick");
    wait_until_cleared(&target);
    assert!(
        target.open().is_some_and(|opened| opened.is_ok()),
        "a fresh cache opens"
    );
}

/// Judge round 1: a sync opens its cache under the gate, so a session writing to it must not keep the gate. The
/// open gives up at once with an error the pass retries, and a sign-out's start never waits behind it.
#[test]
fn an_open_under_the_gate_never_waits_long_on_a_busy_cache() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let root = tmp.path();
    let cache = ProjectCache::path(root, "gw|person|org", PROJECT);
    drop(ProjectCache::open(&cache).expect("open"));
    let session = rusqlite::Connection::open(&cache).expect("a session's connection");
    session.execute_batch("begin immediate").expect("the write lock");
    let target = Target {
        project_id: PROJECT.into(),
        cache: cache.clone(),
        root: root.to_path_buf(),
        sign_in: Arc::new(TestSignIn(AtomicBool::new(true))),
        epoch: gate::advance(root, |epoch| epoch),
    };
    let started = std::time::Instant::now();
    assert!(matches!(target.open(), Some(Err(_))), "busy");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the open kept the gate {:?}",
        started.elapsed()
    );
    drop(session);
    assert!(
        target.open().is_some_and(|opened| opened.is_ok()),
        "it opens once the session is done"
    );
}

/// Judge round 2: a connection that holds the cache exclusively (a closing session that checkpoints, for one) keeps
/// even a reader out. A restore's open under the gate gives up at once too.
#[test]
fn an_open_of_an_existing_cache_under_the_gate_never_waits_long_on_a_held_cache() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let root = tmp.path();
    let cache = ProjectCache::path(root, "gw|person|org", PROJECT);
    drop(ProjectCache::open(&cache).expect("open"));
    let session = rusqlite::Connection::open(&cache).expect("a session's connection");
    session
        .execute_batch("pragma locking_mode = exclusive; begin exclusive")
        .expect("the exclusive lock");
    let target = Target {
        project_id: PROJECT.into(),
        cache: cache.clone(),
        root: root.to_path_buf(),
        sign_in: Arc::new(TestSignIn(AtomicBool::new(true))),
        epoch: gate::advance(root, |epoch| epoch),
    };
    let started = std::time::Instant::now();
    assert!(matches!(target.open_existing(), Some(Err(_))), "held");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the open kept the gate {:?}",
        started.elapsed()
    );
    drop(session);
    assert!(
        matches!(target.open_existing(), Some(Ok(Some(_)))),
        "it opens once the session is done"
    );
}

/// Judge round 3 (D261): the start-up restore waits out a connection that holds the synced cache for a while (a
/// checkpoint, for one), though each of its opens under the gate gives up quickly. It still finds the cache's notes.
#[test]
fn the_restore_waits_out_a_cache_held_for_a_moment() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let root = tmp.path();
    let cache = ProjectCache::path(root, "gw|person|org", PROJECT);
    {
        let mut synced = ProjectCache::open(&cache).expect("open");
        let gateway = Fake::new();
        assert_eq!(
            block_on(sync_once(&mut synced, &gateway, PROJECT, now)).expect("pass"),
            Status::Synced
        );
    }
    let target = Target {
        project_id: PROJECT.into(),
        cache: cache.clone(),
        root: root.to_path_buf(),
        sign_in: Arc::new(TestSignIn(AtomicBool::new(true))),
        epoch: gate::advance(root, |epoch| epoch),
    };
    let expected = restored(&target);
    assert!(expected.is_some(), "a synced cache restores");
    let (held, holding) = std::sync::mpsc::channel();
    let path = cache.clone();
    let session = std::thread::spawn(move || {
        let session = rusqlite::Connection::open(&path).expect("a session's connection");
        session
            .execute_batch("pragma locking_mode = exclusive; begin exclusive")
            .expect("the exclusive lock");
        held.send(()).expect("test");
        std::thread::sleep(Duration::from_millis(300));
    });
    holding.recv().expect("the session holds the cache");
    assert_eq!(restored(&target), expected, "the restore waited the hold out");
    session.join().expect("the session");
}

/// Polls `done` for up to 10 s; the sweep runs on a thread of its own.
fn wait_until(done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "not within 10 s");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Waits until the cleanup ended, its last sweep too, and an open finds no cache. Each open while the cleanup is
/// pending asks for a sweep, and one asked for late goes round once more after the mark went: an open meanwhile is
/// busy, which the app tries again. With no sweep left and no mark, nothing asks for another.
fn wait_until_cleared(target: &Target) {
    wait_until(|| !super::super::sweep::sweeping(&target.root) && matches!(target.open_existing(), Some(Ok(None))));
}

/// #2083 (D171/D172): the sweep removes outside the cache gate. A session that holds a cache's write lock keeps its
/// removal waiting on SQLite; meanwhile the gate stays free, so a sign-in's start (`gate::advance`, on the app's
/// thread) and the app's own sign-out handler never wait behind it. The cache goes once the session lets go.
#[test]
fn a_busy_cache_never_keeps_the_gate_while_the_sweep_waits() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let root = tmp.path();
    let leftover = ProjectCache::path(root, "gw|person|org", PROJECT);
    drop(ProjectCache::open(&leftover).expect("open"));
    let session = rusqlite::Connection::open(&leftover).expect("a session's connection");
    session.execute_batch("begin immediate").expect("the write lock");
    super::super::cleanup::mark_sign_out(root.to_path_buf());
    // The sweep is inside the removal, waiting on the busy cache.
    wait_until(|| super::super::sweep::removing(root));
    let started = std::time::Instant::now();
    gate::advance(root, |epoch| epoch);
    super::super::cleanup::sign_out(root.to_path_buf());
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the gate waited {:?}",
        started.elapsed()
    );
    assert!(leftover.exists(), "still busy");
    drop(session);
    wait_until(|| !leftover.exists() && !super::super::cleanup::sign_out_pending(root));
}

/// #2083 item 2: a sign-out marks its cleanup before the credential goes. A sign-in that comes before the app handles
/// the sign-out finds it pending: the old account's synced cache is never restored or opened while it is still there,
/// and once the sweep removed it a fresh cache opens.
#[test]
fn a_sign_in_before_the_sign_out_is_handled_still_finds_the_cleanup_pending() {
    use super::super::cleanup::REFUSED;
    let tmp = tempfile::tempdir().expect("temp dir");
    let root = tmp.path();
    let leftover = ProjectCache::path(root, "gw|person|org", PROJECT);
    {
        let mut cache = ProjectCache::open(&leftover).expect("open");
        let gateway = Fake::new();
        assert_eq!(
            block_on(sync_once(&mut cache, &gateway, PROJECT, now)).expect("pass"),
            Status::Synced
        );
    }
    // The removal can't go yet, so the old cache is still there when the new sign-in looks.
    REFUSED.lock().expect("seam").insert(leftover.clone());
    super::super::cleanup::mark_sign_out(root.to_path_buf());
    // The new sign-in's sync, before the app ran the cleanup.
    let target = Target {
        project_id: PROJECT.into(),
        cache: leftover.clone(),
        root: root.to_path_buf(),
        sign_in: Arc::new(TestSignIn(AtomicBool::new(true))),
        epoch: gate::advance(root, |epoch| epoch),
    };
    assert_eq!(restored(&target), None, "never restored");
    assert!(!matches!(target.open(), Some(Ok(_))), "never opened");
    assert!(leftover.exists(), "the old cache is still there, unread");
    REFUSED.lock().expect("seam").remove(&leftover);
    wait_until_cleared(&target);
    assert!(
        target.open().is_some_and(|opened| opened.is_ok()),
        "a fresh cache opens"
    );
    assert_eq!(restored(&target), None, "the fresh cache never synced");
    assert!(!super::super::cleanup::sign_out_pending(root));
}

/// #2083 item 2: the sign-out's mark starts the removal in the background. The next sign-in links no project, so no
/// sync ever opens a cache to run the pending cleanup: the old cache and its unsent change go anyway, and the mark
/// with them.
#[test]
fn a_sign_out_removes_the_caches_when_no_project_syncs_after_it() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let root = tmp.path();
    let leftover = ProjectCache::path(root, "gw|person|org", PROJECT);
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
    super::super::cleanup::mark_sign_out(root.to_path_buf());
    // Nothing here opens a cache: only the removal the mark started can take it away.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while (leftover.exists() || super::super::cleanup::sign_out_pending(root)) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!leftover.exists(), "the cache and its unsent change went");
    assert!(
        !super::super::cleanup::sign_out_pending(root),
        "the mark went with them"
    );
}

/// #2072 judge item 8: the populated cache itself won't go at sign-out. The same account signs in again before the
/// background retry runs: nothing opens or restores it, and the retry, which outlives the sign-in, deletes it unread.
#[test]
fn the_retry_deletes_a_populated_cache_that_would_not_go_past_a_new_sign_in() {
    use super::super::cleanup::REFUSED;
    use super::super::sweep::test_events::{self, Event};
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
    // The disk refuses to remove it now.
    let stick = |on: bool| {
        let mut refused = REFUSED.lock().expect("seam");
        if on {
            refused.insert(leftover.clone());
        } else {
            refused.remove(&leftover);
        }
    };
    stick(true);
    let sweep = test_events::observe(&root);
    super::super::cleanup::sign_out(root.clone());
    let timeout = Duration::from_secs(10);
    assert_eq!(sweep.recv_timeout(timeout), Ok(Event::FirstAttemptFailed));
    assert!(leftover.exists(), "the removal failed");

    // The same account signs in again while the cache still cannot be removed.
    let target = Target {
        project_id: PROJECT.into(),
        cache: leftover.clone(),
        root: root.clone(),
        sign_in: Arc::new(TestSignIn(AtomicBool::new(true))),
        epoch: gate::advance(&root, |epoch| epoch),
    };
    assert_eq!(restored(&target), None, "never restored");
    assert!(!matches!(target.open(), Some(Ok(_))), "never synced");
    assert!(leftover.exists(), "still stuck");
    stick(false);
    // Nothing here opens the cache again: only the retry the sign-out scheduled can remove it now.
    // The sweep can delete the database before it clears the sign-out mark.
    assert_eq!(sweep.recv_timeout(timeout), Ok(Event::Finished));
    assert!(!leftover.exists(), "the sign-out's retry deleted it, unread");
    assert!(matches!(target.open_existing(), Some(Ok(None))));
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
