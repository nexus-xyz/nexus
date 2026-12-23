//! An error that heals (a 502, a sandbox still starting, a dropped hello) is waited out, not shown as a failure; and a
//! wake that never connects stops counting.

use std::sync::Arc;

use super::reconnect_tests::{NoSink, running};
use super::*;
use crate::boat::Boat;
use crate::fake::{Config, FakeBoat};

/// A start that has said its steps up to `step`, as a create or a wake does.
fn coming_up(inner: &Inner, id: &str, step: CloudStep) {
    inner.progress(id, step, Some("Starting the machine"), None);
}

/// A running machine whose relay stands still: its own connects in the background (which fail here, with no host)
/// do not race the steps a test says.
async fn still() -> super::reconnect_tests::Rig {
    let rig = running().await;
    let live = rig.cloud.inner.live_get(&rig.id).expect("live");
    let remote = live.remote().expect("its relay");
    remote.hold();
    remote.wait_for_link().await;
    live.set_failed(None);
    rig
}

fn last(inner: &Inner, id: &str) -> CloudProgress {
    inner
        .live_get(id)
        .and_then(|live| live.progress.lock().ok()?.clone())
        .expect("a step")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gateway_error_that_heals_is_waited_out_not_failed() {
    let rig = still().await;
    let inner = &rig.cloud.inner;
    let owner = inner.owner().expect("signed in");
    coming_up(inner, &rig.id, CloudStep::Start);
    let bad_gateway = CloudError::Api {
        status: 502,
        code: "sandbox_direct_failed".into(),
        message: String::new(),
    };
    let stopped = inner.stop(owner, &rig.id, CloudStep::Start, bad_gateway);
    assert!(stopped.heals);
    let live = inner.live_get(&rig.id).expect("live");
    // A call waiting on the machine goes on waiting: nothing failed.
    assert_eq!(live.failed(), None);
    let step = last(inner, &rig.id);
    assert_eq!((step.error, step.detail.as_deref()), (None, Some(RECONNECTING)));

    // Only a person can fix this one: it fails, with Try again.
    let refused = CloudError::OverBudget;
    let stopped = inner.stop(owner, &rig.id, CloudStep::Start, refused);
    assert!(!stopped.heals);
    assert!(live.failed().is_some());
    let _ = std::fs::remove_dir_all(&rig.env.data);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failure_only_a_person_can_fix_is_retried_three_times_at_most() {
    let rig = still().await;
    let inner = &rig.cloud.inner;
    let owner = inner.owner().expect("signed in");
    coming_up(inner, &rig.id, CloudStep::Start);
    let stopped = inner.stop(owner, &rig.id, CloudStep::Start, role_refused());
    let live = inner.live_get(&rig.id).expect("live");
    assert_eq!(last(inner, &rig.id).retry, None, "the first failure is no retry");
    let wakes = || {
        rig.gateway
            .calls()
            .iter()
            .filter(|call| call.path.ends_with("/wake"))
            .count()
    };
    let before = wakes();

    // A call right after the failure answers it at once: it does not wake the machine again.
    let answer = rig.cloud.awake(&rig.id).await;
    assert_eq!(answer.err(), Some(stopped.message.clone()));
    assert_eq!(wakes(), before, "a call woke the machine right after a refusal");

    // Every retry used: the same, however long after.
    let later = Instant::now() + Duration::from_secs(3600);
    for _ in 0..AUTO_RETRIES {
        assert!(live.retries.take(later));
    }
    let answer = rig.cloud.awake(&rig.id).await;
    assert_eq!(answer.err(), Some(stopped.message));
    assert_eq!(wakes(), before, "a call woke the machine after its last retry");
    inner.stop(owner, &rig.id, CloudStep::Start, role_refused());
    assert_eq!(
        last(inner, &rig.id).retry,
        Some(AUTO_RETRIES),
        "the line can say the retries ran out"
    );

    // Try again is the person's: the count starts over.
    rig.cloud.retry(&rig.id).expect("try again");
    assert_eq!(live.retries.used(), 0);
    let _ = std::fs::remove_dir_all(&rig.env.data);
}

/// A refusal a person can fix but that may change soon: an admin can grant the role.
fn role_refused() -> CloudError {
    CloudError::Api {
        status: 403,
        code: "forbidden".into(),
        message: String::new(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_spent_budget_is_not_woken_again_until_the_person_acts() {
    let rig = still().await;
    let inner = &rig.cloud.inner;
    let owner = inner.owner().expect("signed in");
    rig.cloud.sleep(&rig.id).await.expect("asleep");
    rig.gateway.refuse_wakes(Some((402, "budget_exceeded")));
    coming_up(inner, &rig.id, CloudStep::Start);
    let stopped = inner.stop(owner, &rig.id, CloudStep::Start, CloudError::OverBudget);
    assert!(!stopped.heals);
    let live = inner.live_get(&rig.id).expect("live");
    let wakes = || {
        rig.gateway
            .calls()
            .iter()
            .filter(|call| call.path.ends_with("/wake"))
            .count()
    };
    let before = wakes();

    // An hour on, when another failure's retries would be due, each call still answers the refusal at once.
    let long_ago = Instant::now()
        .checked_sub(Duration::from_secs(3600))
        .expect("an earlier instant");
    live.retries.failed(long_ago);
    for _ in 0..=AUTO_RETRIES {
        let answer = rig.cloud.awake(&rig.id).await;
        assert_eq!(answer.err(), Some(stopped.message.clone()));
    }
    assert_eq!(wakes(), before, "a call woke the machine again after a spent budget");
    assert_eq!(last(inner, &rig.id).code.as_deref(), Some("budget_exceeded"));

    // The person's Wake asks Gateway once more.
    rig.cloud.wake(&rig.id).expect("a wake");
    assert_eq!(live.retries.used(), 0);
    let _ = std::fs::remove_dir_all(&rig.env.data);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_hello_fails_only_once_the_link_gives_up() {
    let rig = still().await;
    let inner = &rig.cloud.inner;
    let owner = inner.owner().expect("signed in");
    coming_up(inner, &rig.id, CloudStep::Connect);
    let sink = CloudSink {
        inner: Arc::downgrade(inner),
        id: rig.id.clone(),
        owner,
        app: Arc::new(NoSink),
    };
    let lost = |retry_in_secs| Status::Unreachable {
        error: "HTTP 502".into(),
        retry_in_secs,
    };
    sink.status(&lost(4));
    let live = inner.live_get(&rig.id).expect("live");
    assert_eq!(live.failed(), None, "a link that tries again failed the start");
    assert_eq!(last(inner, &rig.id).detail.as_deref(), Some(RECONNECTING));
    sink.status(&lost(0));
    assert!(live.failed().is_some(), "a link that gave up did not fail the start");
    let _ = std::fs::remove_dir_all(&rig.env.data);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wake_that_never_connects_stops_counting() {
    let rig = still().await;
    let inner = &rig.cloud.inner;
    let owner = inner.owner().expect("signed in");
    let live = inner.live_get(&rig.id).expect("live");
    live.ask_wake();
    assert!(live.waking());
    // The wake was asked for longer ago than any wake takes, and it never connected.
    let long_ago = Instant::now()
        .checked_sub(WAKE_DEADLINE + Duration::from_secs(1))
        .expect("an earlier instant");
    *live.wake_at.lock().expect("wake_at") = Some(long_ago);
    *live.woke.lock().expect("woke") = Some(long_ago);
    assert!(!live.waking());
    // Gateway put it to sleep when idle: that holds now, instead of the stuck flag waking it again.
    let sleeping = Machine {
        id: rig.id.clone(),
        name: String::new(),
        state: ProviderState::Sleeping,
        provider_state: "sleeping".into(),
        size: None,
        labels: Default::default(),
        stopped_at: None,
        data_expired_at: None,
    };
    inner.apply(owner, &rig.id, &sleeping, Instant::now());
    assert!(live.asleep.load(Ordering::SeqCst));
    let _ = std::fs::remove_dir_all(&rig.env.data);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_missing_history_page_is_not_an_empty_session() {
    let rig = still().await;
    rig.cloud.sleep(&rig.id).await.expect("asleep");
    let read = || rig.cloud.history(&rig.id, "t_1", history::Page::Tail, 50);
    let empty = read().await.expect("no events yet");
    assert!(empty.enabled && empty.events.is_empty());

    let message = r#"{"kind":"user","text":"First message"}"#;
    rig.gateway.store_history(&rig.id, "t_1", &[(1, 1, Some(message))]);
    rig.gateway.refuse(Some((404, "not_found")));
    assert!(read().await.is_err(), "a 404 must let the person try again");

    rig.gateway.refuse(None);
    let page = read().await.expect("history available again");
    assert_eq!(page.events[0].body.as_deref(), Some(message));
    assert!(!rig.gateway.calls().iter().any(|call| call.path.ends_with("/wake")));
    let _ = std::fs::remove_dir_all(&rig.env.data);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sleeping_sessions_history_waits_out_a_gateway_blip() {
    let rig = running().await;
    // Gateway answers 503 for a moment, then is back: the read asks again and gets the page.
    rig.gateway.refuse(Some((503, "overloaded")));
    let read = rig.cloud.history(&rig.id, "t_1", history::Page::Tail, 50);
    let back = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        rig.gateway.refuse(None);
    };
    let (read, ()) = futures::join!(read, back);
    assert!(read.is_ok(), "{read:?}");

    // A refusal that lasts fails at once, with no wait.
    rig.gateway.refuse(Some((403, "forbidden")));
    let asked = Instant::now();
    let refused = rig.cloud.history(&rig.id, "t_1", history::Page::Tail, 50).await;
    assert!(refused.is_err());
    assert!(asked.elapsed() < Duration::from_millis(250), "{:?}", asked.elapsed());
    let _ = std::fs::remove_dir_all(&rig.env.data);
}

/// A sleep that never ends: the wake says it waits, keeps the machine's own state, then fails with the reason. It used
/// to read as starting, then the machine was parked again with no word.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wake_of_a_machine_that_never_stops_says_so() {
    let rig = still().await;
    let inner = &rig.cloud.inner;
    let owner = inner.owner().expect("signed in");
    let boat = FakeBoat::start(Config {
        stop_after: Duration::from_secs(3600),
        ..Config::default()
    })
    .await
    .expect("the fake boat");
    let provider = Boat::new(Some(&boat.url()), "boat_fake", None).expect("a client");
    let stuck = boat.insert("ready");
    provider.sleep(&stuck).await.expect("stopping");

    let progress = inner.progress_of(owner, &rig.id, Steps::Wake);
    let error = wake_up(&provider, &stuck, Duration::ZERO, &*progress)
        .await
        .expect_err("it never stops");
    let step = last(inner, &rig.id);
    assert_eq!((step.detail.as_deref(), step.wake), (Some(STOPPING), true));
    assert_eq!(inner.cloud_setting(&rig.id).expect("saved").state, CloudState::Stopping);

    let stopped = inner.stop(owner, &rig.id, CloudStep::Start, error);
    assert!(
        !stopped.heals,
        "the relay would retry until the wake runs out, in silence"
    );
    assert_eq!(last(inner, &rig.id).error, Some(stopped.message));
    assert!(!boat.calls().iter().any(|call| call.path.ends_with("/resume")));
    let _ = std::fs::remove_dir_all(&rig.env.data);
}
