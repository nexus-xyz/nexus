//! When a capture stops by itself: at the longest capture the Gateway allows, or when the calendar event has ended
//! and nobody has spoken for [`SILENCE`]. The calendar's end alone never stops it.

use std::time::Duration;

use nexus_client::meetings::StopReason;

/// How long nobody speaks after the event's end before the capture stops.
pub const SILENCE: Duration = Duration::from_secs(10 * 60);

/// What a capture knows when it checks its limits.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    /// Since the capture started.
    pub elapsed: Duration,
    /// The longest capture (`maxSeconds`).
    pub max: Duration,
    /// Since the calendar event ended. None without an event, or before its end.
    pub after_end: Option<Duration>,
    /// Since the last finished turn, or since the start.
    pub quiet: Duration,
}

/// The reason to stop now, if any.
pub fn due(clock: Clock) -> Option<StopReason> {
    if clock.elapsed >= clock.max {
        return Some(StopReason::MaxLength);
    }
    let after_end = clock.after_end?;
    (after_end >= SILENCE && clock.quiet >= SILENCE).then_some(StopReason::Silence)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    fn clock(elapsed: u32, after_end: Option<u32>, quiet: u32) -> Clock {
        Clock {
            elapsed: MIN * elapsed,
            max: MIN * 240,
            after_end: after_end.map(|minutes| MIN * minutes),
            quiet: MIN * quiet,
        }
    }

    #[test]
    fn the_longest_capture_stops_it() {
        assert_eq!(due(clock(239, None, 0)), None);
        assert_eq!(due(clock(240, None, 0)), Some(StopReason::MaxLength));
    }

    #[test]
    fn the_events_end_alone_does_not_stop_it() {
        assert_eq!(due(clock(40, Some(30), 2)), None, "people still talk");
        assert_eq!(due(clock(40, Some(5), 20)), None, "ended five minutes ago");
        assert_eq!(
            due(clock(40, None, 30)),
            None,
            "no event: only the person or the limit stops it"
        );
    }

    #[test]
    fn ten_quiet_minutes_after_the_end_stop_it() {
        assert_eq!(due(clock(40, Some(10), 10)), Some(StopReason::Silence));
    }
}
