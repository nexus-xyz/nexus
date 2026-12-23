//! How often a call tries a cloud machine again by itself after a failure only a person can fix: a refused role, a
//! lost disk. Each call that needs the machine (a read the screen makes as it shows, a send) would wake
//! it again, so the line over the composer flipped between "Waking the machine" and the failure for as long as the
//! session stayed open. Now a call tries again at most [`AUTO_RETRIES`] times, each after a longer wait
//! ([`WAITS`]), and then only "Try again" or Wake does. A refusal that stands until the person acts or the month
//! resets (a spent budget, a used-up trial) takes no retry at all ([`AutoRetry::spend`]).

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How many times calls try a machine again by themselves after a failure only a person can fix.
pub const AUTO_RETRIES: u32 = 3;

/// How long after the last failure each retry may go: a call before then answers that failure at once.
const WAITS: [Duration; AUTO_RETRIES as usize] =
    [Duration::from_secs(5), Duration::from_secs(15), Duration::from_secs(30)];

/// One machine's retries since a person last asked for it, or since it last connected.
#[derive(Debug, Default)]
pub(super) struct AutoRetry(Mutex<State>);

#[derive(Debug, Default, Clone, Copy)]
struct State {
    /// The retries taken.
    used: u32,
    /// When the last try failed.
    failed_at: Option<Instant>,
}

impl AutoRetry {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A try failed at `now`: the next retry waits from here.
    pub(super) fn failed(&self, now: Instant) {
        self.state().failed_at = Some(now);
    }

    /// Whether a call may try again at `now`, taking one retry when it may. False once all are used, or before the
    /// next one's wait is over.
    pub(super) fn take(&self, now: Instant) -> bool {
        let mut state = self.state();
        let Some(wait) = WAITS.get(state.used as usize) else {
            return false;
        };
        if state
            .failed_at
            .is_some_and(|at| now.saturating_duration_since(at) < *wait)
        {
            return false;
        }
        state.used += 1;
        true
    }

    /// The retries taken so far: 0 before the first.
    pub(super) fn used(&self) -> u32 {
        self.state().used
    }

    /// The failure stands until a person acts (a spent budget): no retry goes until [`AutoRetry::reset`].
    pub(super) fn spend(&self) {
        self.state().used = AUTO_RETRIES;
    }

    /// A person asked for a try (Try again, Wake), or the machine connected: the count starts over.
    pub(super) fn reset(&self) {
        *self.state() = State::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_retries_three_times_each_after_a_longer_wait_then_stops() {
        let retry = AutoRetry::default();
        let start = Instant::now();
        let mut at = start;
        for (taken, wait) in WAITS.iter().enumerate() {
            retry.failed(at);
            assert!(!retry.take(at), "retry {} went before its wait", taken + 1);
            assert!(!retry.take(at + *wait - Duration::from_millis(1)));
            at += *wait;
            assert!(retry.take(at), "retry {} did not go after its wait", taken + 1);
            assert_eq!(retry.used(), taken as u32 + 1);
        }
        retry.failed(at);
        assert!(!retry.take(at + Duration::from_secs(3600)), "a fourth retry went");
        assert_eq!(retry.used(), AUTO_RETRIES);
    }

    #[test]
    fn a_person_asking_starts_the_count_over() {
        let retry = AutoRetry::default();
        let now = Instant::now();
        for _ in 0..AUTO_RETRIES {
            assert!(retry.take(now + Duration::from_secs(60)));
        }
        assert!(!retry.take(now + Duration::from_secs(60)));
        retry.reset();
        assert_eq!(retry.used(), 0);
        retry.failed(now);
        assert!(retry.take(now + WAITS[0]));
    }

    #[test]
    fn a_lasting_refusal_takes_no_retry_until_a_person_asks() {
        let retry = AutoRetry::default();
        let now = Instant::now();
        retry.failed(now);
        retry.spend();
        assert!(
            !retry.take(now + Duration::from_secs(3600)),
            "a spent budget was retried"
        );
        retry.reset();
        assert!(retry.take(now), "a person's try was refused");
    }
}
