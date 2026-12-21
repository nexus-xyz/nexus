//! What a Stop shows while it happens (design `pag_5Ap02ineRhz2`, boards T1–T4). A press records the stop at once, so
//! the row answers before the session list does. The record moves on as the list catches up: "Stopping" until the
//! session no longer runs, a check that holds for `motion::SLOW`, and "Try again" when it still runs after
//! [`STUCK_AFTER`]. Pure, so the table of cases is tested without GPUI.

use std::time::{Duration, Instant};

use nexus_desktop_ui::motion;

use crate::session_list::State;

/// How long a session may keep running after a press before the row says it didn't stop.
pub const STUCK_AFTER: Duration = Duration::from_secs(15);
/// How long the check holds once the session stopped (T3).
pub const HOLD: Duration = motion::SLOW;
/// The check's fade after its hold.
pub const FADE: Duration = motion::UI_EXIT;

/// Where one session's stop is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopping {
    /// Asked at this time; the session still runs.
    Asked(Instant),
    /// It stopped at this time: the check shows until `HOLD + FADE` later.
    Stopped(Instant),
    /// It still ran `STUCK_AFTER` after the press.
    Stuck,
}

/// What the row's stop control shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pill {
    /// The stop square and "Stop".
    Stop,
    /// A circle with the turning ring; it ignores clicks.
    Stopping,
    /// A circle with a check, for the hold.
    Stopped,
    /// The stop square and "Try again".
    TryAgain,
    /// Nothing: the session is not running.
    None,
}

/// A press: a stop already asked is not asked again.
pub fn press(record: Option<Stopping>, now: Instant) -> Option<Stopping> {
    match record {
        Some(Stopping::Asked(at)) => Some(Stopping::Asked(at)),
        _ => Some(Stopping::Asked(now)),
    }
}

/// The record once the session list says whether the session still runs. None drops it.
pub fn advance(record: Option<Stopping>, live: bool, now: Instant) -> Option<Stopping> {
    match record? {
        Stopping::Asked(_) if !live => Some(Stopping::Stopped(now)),
        Stopping::Asked(at) if now.saturating_duration_since(at) >= STUCK_AFTER => Some(Stopping::Stuck),
        Stopping::Asked(at) => Some(Stopping::Asked(at)),
        // It started again during the hold (a message woke it): show it as it is.
        Stopping::Stopped(_) if live => None,
        Stopping::Stopped(at) if now.saturating_duration_since(at) >= HOLD + FADE => None,
        Stopping::Stopped(at) => Some(Stopping::Stopped(at)),
        Stopping::Stuck if live => Some(Stopping::Stuck),
        Stopping::Stuck => None,
    }
}

/// The control a row shows for its record and whether the session runs.
pub fn pill(record: Option<Stopping>, live: bool) -> Pill {
    match (record, live) {
        (Some(Stopping::Asked(_)), _) => Pill::Stopping,
        (Some(Stopping::Stopped(_)), _) => Pill::Stopped,
        (Some(Stopping::Stuck), true) => Pill::TryAgain,
        (_, true) => Pill::Stop,
        (_, false) => Pill::None,
    }
}

/// The State column's words: "Stopping…" while asked, "Working · didn't stop" when stuck, else the state's own.
pub fn words(record: Option<Stopping>, state: State) -> String {
    match record {
        Some(Stopping::Asked(_)) if state.live() => "Stopping…".into(),
        Some(Stopping::Stuck) if state.live() => format!("{} · didn't stop", state.label()),
        _ => state.label(),
    }
}

/// The next time the record changes on its own, with no news from the list: the stuck mark or the hold's end.
pub fn wakes_at(record: Stopping) -> Option<Instant> {
    match record {
        Stopping::Asked(at) => Some(at + STUCK_AFTER),
        Stopping::Stopped(at) => Some(at + HOLD + FADE),
        Stopping::Stuck => None,
    }
}
