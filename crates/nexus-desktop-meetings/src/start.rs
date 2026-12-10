//! How a capture begins: at once, after the auto-start countdown, after the first-capture notice, or by asking.
//!
//! The notice says the person must tell the other participants. It shows before the first capture, and before each
//! capture of a meeting with invitees outside the person's domain. An auto-start never skips it: a series that would
//! start by itself asks instead while the notice is due. An auto-start still shows the pill, its countdown, and a
//! notification.

use std::time::Duration;

/// How long the auto-start countdown runs. Stop cancels it, and nothing is created.
pub const COUNTDOWN: Duration = Duration::from_secs(5);

/// The first-capture notice's title and lines.
pub const NOTICE_TITLE: &str = "Tell the people in the meeting that Nexus takes notes.";
pub const NOTICE_LINES: [&str; 2] = [
    "Nexus Desktop transcribes your microphone and the call's audio as text while the pill shows. No audio is kept.",
    "Stop at any time from the pill or the menu bar.",
];
/// The notice's buttons.
pub const NOTICE_CONTINUE: &str = "Take Notes";
pub const NOTICE_CANCEL: &str = "Cancel";
/// The calendar notice's buttons.
pub const OFFER_RECORD: &str = "Record";
pub const OFFER_NOT_NOW: &str = "Not now";

/// Who asked for the capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The person: the command, the menu, or Record on the calendar notice.
    Person,
    /// A series the person set to start by itself.
    AutoStart,
}

/// What happens next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Begin {
    /// Start the capture.
    Now,
    /// Show the pill's countdown, then start.
    Countdown,
    /// Show the notice; its Take Notes starts.
    Notice,
    /// Show the calendar notice instead of starting by itself.
    Ask,
}

/// How a capture that `asked` begins. `seen` says the person has read the notice once; `outsiders` that an invitee is
/// outside their domain.
pub fn begin(asked: Asked, seen: bool, outsiders: bool) -> Begin {
    let notice = !seen || outsiders;
    match (asked, notice) {
        (Asked::Person, true) => Begin::Notice,
        (Asked::Person, false) => Begin::Now,
        (Asked::AutoStart, true) => Begin::Ask,
        (Asked::AutoStart, false) => Begin::Countdown,
    }
}

/// Whole seconds left in a countdown `elapsed` in, rounded up; none once it has run out.
pub fn seconds_left(elapsed: Duration) -> Option<u64> {
    let left = COUNTDOWN.checked_sub(elapsed).filter(|left| !left.is_zero())?;
    Some(left.as_millis().div_ceil(1000) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_capture_and_a_meeting_with_outsiders_show_the_notice() {
        assert_eq!(begin(Asked::Person, false, false), Begin::Notice);
        assert_eq!(begin(Asked::Person, true, true), Begin::Notice);
        assert_eq!(begin(Asked::Person, true, false), Begin::Now);
    }

    #[test]
    fn an_auto_start_counts_down_and_asks_while_the_notice_is_due() {
        assert_eq!(begin(Asked::AutoStart, true, false), Begin::Countdown);
        assert_eq!(begin(Asked::AutoStart, false, false), Begin::Ask);
        assert_eq!(begin(Asked::AutoStart, true, true), Begin::Ask);
    }

    #[test]
    fn the_countdown_shows_five_to_one_then_runs_out() {
        let at = |ms| seconds_left(Duration::from_millis(ms));
        assert_eq!(at(0), Some(5));
        assert_eq!(at(1), Some(5));
        assert_eq!(at(1000), Some(4));
        assert_eq!(at(4999), Some(1));
        assert_eq!(at(5000), None);
        assert_eq!(at(9000), None);
    }
}
