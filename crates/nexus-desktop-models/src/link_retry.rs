//! When the window sends held project links again by itself (#2061, D269). A refusal that can clear by itself (the
//! background service not reached yet, a lost answer, a busy store: `nexus_remote::engine::LinkRefusal`) tries again
//! after [`wait`]: 2 s, doubling to 60 s, with jitter, at most [`TRIES`] times. After that, or after a refusal that
//! lasts, the links stay held until they change, as before.
//!
//! Each hold has a generation. A timer armed for one hold does nothing once a newer hold, new links or another account
//! replaced it.

use std::hash::{BuildHasher, RandomState};
use std::time::Duration;

/// How many times held links go again by themselves.
pub const TRIES: u32 = 6;
const FIRST: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(60);

/// The wait before retry `taken` (0 for the first), spread by `jitter` in [0, 1] over 75% to 125% of its step, so
/// windows refused together don't come back together. None once [`TRIES`] were taken.
pub fn wait(taken: u32, jitter: f64) -> Option<Duration> {
    if taken >= TRIES {
        return None;
    }
    let step = FIRST.saturating_mul(1 << taken.min(16)).min(LONGEST);
    Some(step.mul_f64(0.75 + 0.5 * jitter.clamp(0.0, 1.0)))
}

/// A number in [0, 1) for [`wait`], from the process's random hash keys.
pub fn jitter() -> f64 {
    (RandomState::new().hash_one(0u8) >> 11) as f64 / (1u64 << 53) as f64
}

/// The retries of the window's held links.
#[derive(Debug, Default)]
pub struct Retry {
    generation: u64,
    taken: u32,
}

impl Retry {
    /// The links were held again: timers armed before now lapse.
    pub fn hold(&mut self) {
        self.generation += 1;
    }

    /// Other links, or none: the count starts over, and timers armed before now lapse.
    pub fn reset(&mut self) {
        self.generation += 1;
        self.taken = 0;
    }

    /// Take one retry of the current hold: its generation and how long to wait. None once all were taken.
    pub fn arm(&mut self, jitter: f64) -> Option<(u64, Duration)> {
        let wait = wait(self.taken, jitter)?;
        self.taken += 1;
        Some((self.generation, wait))
    }

    /// Whether a timer armed with `generation` still belongs to the current hold.
    pub fn current(&self, generation: u64) -> bool {
        self.generation == generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_from_two_seconds_to_a_minute_with_jitter_then_stops() {
        let steps: Vec<_> = (0..TRIES).map(|taken| wait(taken, 0.5)).collect();
        let secs = [2, 4, 8, 16, 32, 60].map(|secs| Some(Duration::from_secs(secs)));
        assert_eq!(steps, secs);
        assert_eq!(wait(0, 0.0), Some(Duration::from_millis(1500)));
        assert_eq!(wait(5, 1.0), Some(Duration::from_secs(75)));
        assert_eq!(wait(TRIES, 0.5), None);
        assert!((0.0..1.0).contains(&jitter()));
    }

    #[test]
    fn a_newer_hold_or_other_links_lapse_older_timers_and_other_links_start_the_count_over() {
        let mut retry = Retry::default();
        retry.hold();
        let (first, _) = retry.arm(0.5).unwrap();
        assert!(retry.current(first));
        retry.hold();
        assert!(!retry.current(first), "a newer hold");
        for _ in 1..TRIES {
            assert!(retry.arm(0.5).is_some());
        }
        assert_eq!(retry.arm(0.5), None, "the cap");
        retry.reset();
        let (after, wait) = retry.arm(0.5).unwrap();
        assert_eq!(wait, Duration::from_secs(2), "other links start over");
        assert!(retry.current(after));
    }
}
