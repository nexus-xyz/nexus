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
    let start = Start {
        stopped: Arc::new(move || read.load(Ordering::SeqCst)),
        asks: None,
    };
    let wait = within(
        start,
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

#[derive(Default)]
struct Asked(
    std::sync::Mutex<Vec<(Duration, &'static str)>>,
    Option<tokio::time::Instant>,
);

impl Asked {
    fn new() -> Arc<Asked> {
        Arc::new(Asked(Default::default(), Some(tokio::time::Instant::now())))
    }
    fn says(&self, what: &'static str) {
        let at = self.1.expect("when it began").elapsed();
        self.0.lock().expect("asked").push((at, what));
    }
    fn heard(&self) -> Vec<(Duration, &'static str)> {
        self.0.lock().expect("asked").clone()
    }
}

impl Asks for Asked {
    fn opens(&self, _: SessionAgent) {
        self.says("opens");
    }
    fn signed_in(&self) {
        self.says("signed in");
    }
}

fn asking(asked: &Arc<Asked>) -> Start {
    Start {
        stopped: Arc::new(|| false),
        asks: Some(asked.clone()),
    }
}

/// A session that can ask waits past the limit, and asks once the quiet time is over.
#[tokio::test(start_paused = true)]
async fn a_session_that_asks_its_person_waits_for_them() {
    let (quiet, day) = (Duration::from_secs(45), Duration::from_secs(24 * 60 * 60));
    let asked = Asked::new();
    let wait = until_person_signs_in(SessionAgent::Claude, quiet, quiet, tokio::time::sleep(day));
    assert_eq!(within(asking(&asked), wait).await, Some(()));
    assert_eq!(asked.heard(), [(quiet, "opens"), (day, "signed in")]);

    // One that comes in the quiet time is asked of nobody.
    let asked = Asked::new();
    let soon = Duration::from_secs(5);
    let wait = until_person_signs_in(SessionAgent::Claude, quiet, quiet, tokio::time::sleep(soon));
    assert_eq!(within(asking(&asked), wait).await, Some(()));
    assert_eq!(asked.heard(), [(soon, "signed in")]);
}

#[tokio::test(start_paused = true)]
async fn a_session_that_cannot_ask_gives_up_at_the_limit() {
    let began = tokio::time::Instant::now();
    let never = std::future::pending::<()>();
    let came = until_person_signs_in(SessionAgent::Codex, Duration::ZERO, LONG, never).await;
    assert_eq!((came, began.elapsed()), (None, LONG));
}
