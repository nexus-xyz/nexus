use std::sync::atomic::{AtomicBool, Ordering};

use super::*;

const LONG: Duration = Duration::from_secs(600);

#[tokio::test(start_paused = true)]
async fn a_sign_in_that_is_there_already_is_no_wait() {
    let timing = Timing::new();
    let there = timing
        .clone()
        .scope(until_signed_in(SessionAgent::Codex, LONG, async { 7 }))
        .await;
    assert_eq!((there, timing.person()), (Some(7), None));
}

#[tokio::test(start_paused = true)]
async fn the_persons_time_is_a_part_of_its_own() {
    let timing = Timing::new();
    let delay = Duration::from_millis(60);
    let signs_in = tokio::time::sleep(delay);
    let came = timing
        .clone()
        .scope(until_signed_in(SessionAgent::Codex, LONG, signs_in))
        .await;
    assert_eq!(came, Some(()));
    assert_eq!(timing.person(), Some(delay));
    assert_eq!(timing.names(), ["launch checks", "sign-in"]);
}

#[tokio::test(start_paused = true)]
async fn nobody_signs_in_so_it_gives_up_at_its_limit() {
    let began = tokio::time::Instant::now();
    let came = until_signed_in(SessionAgent::Claude, LONG, std::future::pending::<()>()).await;
    assert_eq!((came, began.elapsed()), (None, LONG));
}

#[tokio::test(start_paused = true)]
async fn a_stopped_start_waits_no_longer() {
    let stop = Arc::new(AtomicBool::new(false));
    let read = stop.clone();
    let began = tokio::time::Instant::now();
    let wait = unless(
        Arc::new(move || read.load(Ordering::SeqCst)),
        until_signed_in(SessionAgent::Codex, LONG, std::future::pending::<()>()),
    );
    let person = async {
        tokio::time::sleep(Duration::from_secs(5)).await;
        stop.store(true, Ordering::SeqCst);
    };
    let (came, ()) = tokio::join!(wait, person);
    assert_eq!(came, None);
    assert!(
        began.elapsed() <= Duration::from_secs(5) + STOP_POLL,
        "{:?}",
        began.elapsed()
    );
}

#[tokio::test]
async fn a_start_that_goes_away_still_ends_its_wait() {
    let timing = Timing::new();
    let wait = timing
        .clone()
        .scope(until_signed_in(SessionAgent::Codex, LONG, std::future::pending::<()>()));
    assert!(tokio::time::timeout(Duration::from_millis(20), wait).await.is_err());
    assert!(timing.person().is_some());
}
