//! The stop record's table of cases.

use std::time::{Duration, Instant};

use crate::session_list::State;
use crate::stop_state::{FADE, HOLD, Pill, STUCK_AFTER, Stopping, advance, pill, press, wakes_at, words};

#[test]
fn a_press_asks_once() {
    let t0 = Instant::now();
    let asked = press(None, t0);
    assert_eq!(asked, Some(Stopping::Asked(t0)));
    // A second press keeps the first time, so the stuck mark is not pushed back.
    assert_eq!(press(asked, t0 + Duration::from_secs(3)), asked);
    // After a stuck stop, a press asks again.
    let later = t0 + Duration::from_secs(20);
    assert_eq!(press(Some(Stopping::Stuck), later), Some(Stopping::Asked(later)));
}

#[test]
fn the_list_moves_the_record_on() {
    let t0 = Instant::now();
    let asked = Some(Stopping::Asked(t0));
    let t1 = t0 + Duration::from_secs(2);
    assert_eq!(advance(asked, true, t1), asked, "still running, still asked");
    assert_eq!(advance(asked, false, t1), Some(Stopping::Stopped(t1)));
    assert_eq!(advance(asked, true, t0 + STUCK_AFTER), Some(Stopping::Stuck));
    let stopped = Some(Stopping::Stopped(t1));
    assert_eq!(
        advance(stopped, false, t1 + HOLD),
        stopped,
        "the check holds, then fades"
    );
    assert_eq!(advance(stopped, false, t1 + HOLD + FADE), None);
    assert_eq!(advance(stopped, true, t1), None, "woken again during the hold");
    assert_eq!(advance(Some(Stopping::Stuck), true, t1), Some(Stopping::Stuck));
    assert_eq!(advance(Some(Stopping::Stuck), false, t1), None);
    assert_eq!(advance(None, true, t1), None);
}

#[test]
fn each_record_draws_its_control_and_words() {
    let t0 = Instant::now();
    assert_eq!(pill(None, true), Pill::Stop);
    assert_eq!(pill(None, false), Pill::None);
    assert_eq!(pill(Some(Stopping::Asked(t0)), true), Pill::Stopping);
    assert_eq!(pill(Some(Stopping::Stopped(t0)), false), Pill::Stopped);
    assert_eq!(pill(Some(Stopping::Stuck), true), Pill::TryAgain);
    assert_eq!(words(Some(Stopping::Asked(t0)), State::Working), "Stopping…");
    assert_eq!(words(Some(Stopping::Stuck), State::Working), "Working · didn't stop");
    assert_eq!(words(Some(Stopping::Stopped(t0)), State::Stopped), "Stopped");
    assert_eq!(words(None, State::Working), "Working");
}

#[test]
fn a_record_wakes_the_page_when_it_changes_on_its_own() {
    let t0 = Instant::now();
    assert_eq!(wakes_at(Stopping::Asked(t0)), Some(t0 + STUCK_AFTER));
    assert_eq!(wakes_at(Stopping::Stopped(t0)), Some(t0 + HOLD + FADE));
    assert_eq!(wakes_at(Stopping::Stuck), None);
}
