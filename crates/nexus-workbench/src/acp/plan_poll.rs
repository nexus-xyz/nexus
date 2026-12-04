//! Schedule billing requests without waiting for them in the turn protocol.

use std::time::Duration;
use tokio::time::Instant;

const INTERVAL: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Poll {
    next: Option<Instant>,
    pending: Option<(u64, Instant)>,
    disabled: bool,
}

impl Poll {
    pub(super) fn due(&self, now: Instant) -> Option<Instant> {
        if self.disabled {
            return None;
        }
        Some(
            self.pending
                .map_or_else(|| self.next.unwrap_or(now), |(_, deadline)| deadline),
        )
    }

    pub(super) fn expire(&mut self, now: Instant) -> Option<u64> {
        if let Some((id, deadline)) = self.pending
            && now >= deadline
        {
            self.pending = None;
            return Some(id);
        }
        None
    }

    pub(super) fn send(&mut self, id: u64, now: Instant) {
        self.pending = Some((id, now + TIMEOUT));
        self.next = Some(now + INTERVAL);
    }

    pub(super) fn turn_ended(&mut self, now: Instant) {
        self.next = Some(now);
    }

    pub(super) fn answer(&mut self, id: u64, now: Instant, missing: bool) -> bool {
        let Some((pending, deadline)) = self.pending else {
            return false;
        };
        if id != pending {
            return false;
        }
        self.pending = None;
        if now >= deadline {
            return false;
        }
        self.disabled = missing;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polls_at_open_then_each_minute_and_after_turns() {
        let now = Instant::now();
        let mut poll = Poll::default();
        assert_eq!(poll.due(now), Some(now));
        poll.send(1, now);
        assert_eq!(poll.due(now), Some(now + TIMEOUT));
        assert!(poll.answer(1, now, false));
        assert_eq!(poll.due(now), Some(now + INTERVAL));
        poll.turn_ended(now);
        assert_eq!(poll.due(now), Some(now));
    }

    #[test]
    fn times_out_old_replies_and_stops_for_a_missing_method() {
        let now = Instant::now();
        let mut poll = Poll::default();
        poll.send(1, now);
        assert_eq!(poll.expire(now + TIMEOUT), Some(1));
        assert!(!poll.answer(1, now + TIMEOUT, false));
        assert_eq!(poll.due(now), Some(now + INTERVAL));
        poll.send(2, now + INTERVAL);
        assert!(poll.answer(2, now + INTERVAL, true));
        poll.turn_ended(now + INTERVAL);
        assert_eq!(poll.due(now), None);
    }
}
