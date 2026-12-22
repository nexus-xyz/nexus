//! What an open session's compare cards know of their attempts' checks (verified fan-out, #2010): the last read of
//! each attempt's check, the one "Keep this one" is asking about, and when the next read is due. The app reads the
//! checks and draws the cards (`workspace/compare_card.rs`, `compare_card/checks.rs`).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use nexus_workbench::verify::Reason;
use nexus_workbench::verify_view::{AttemptCheck, CheckWord};

/// How often the checks are read while one is in flight and a card shows.
pub const IN_FLIGHT_READ: Duration = Duration::from_secs(2);
/// How often they are read otherwise, to notice a branch that moved (a verdict gone stale).
pub const IDLE_READ: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct CompareChecks {
    /// The last read of each attempt's check, by session id.
    pub states: HashMap<String, AttemptCheck>,
    /// The attempt whose "Keep this one" asks first, and why. Its row shows the question and two buttons.
    pub asking: Option<(String, Reason)>,
    /// A read is on its way.
    pub reading: bool,
    /// When the next read is due. None: now.
    pub next: Option<Instant>,
}

impl CompareChecks {
    /// A check waits or runs, as last read.
    pub fn in_flight(&self) -> bool {
        self.states
            .values()
            .any(|check| matches!(check.word, CheckWord::Waiting | CheckWord::Checking))
    }

    /// Whether a read is due at `now`: none is on its way and the time passed.
    pub fn due(&self, now: Instant) -> bool {
        !self.reading && self.next.is_none_or(|next| now >= next)
    }

    /// The time to the next read: soon while a check is in flight, else the idle interval.
    pub fn interval(&self) -> Duration {
        if self.in_flight() { IN_FLIGHT_READ } else { IDLE_READ }
    }

    /// Ask for a read at the next frame, as when a check was just queued.
    pub fn read_now(&mut self) {
        self.next = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(word: CheckWord) -> AttemptCheck {
        AttemptCheck {
            thread_id: "a".into(),
            word,
            tested_commit: None,
            head: None,
            reason: None,
            recommended: None,
        }
    }

    #[test]
    fn reads_come_soon_while_a_check_is_in_flight_and_slowly_otherwise() {
        let mut checks = CompareChecks::default();
        assert_eq!(checks.interval(), IDLE_READ);
        checks.states.insert("a".into(), check(CheckWord::Passed));
        assert_eq!(checks.interval(), IDLE_READ);
        checks.states.insert("b".into(), check(CheckWord::Waiting));
        assert_eq!(checks.interval(), IN_FLIGHT_READ);
    }

    #[test]
    fn a_read_is_due_once_its_time_passed_and_none_is_on_its_way() {
        let now = Instant::now();
        let mut checks = CompareChecks::default();
        assert!(checks.due(now));
        checks.next = Some(now + Duration::from_secs(5));
        assert!(!checks.due(now));
        assert!(checks.due(now + Duration::from_secs(5)));
        checks.reading = true;
        assert!(!checks.due(now + Duration::from_secs(5)));
        checks.reading = false;
        checks.read_now();
        assert!(checks.due(now));
    }
}
