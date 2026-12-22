//! How a panel opens and closes: its durations, drop and curve.

use std::time::Duration;

/// How far the panel drops into place as it opens, in points.
pub const DROP: f64 = 5.0;
/// How long it opens and closes. These were Nexus UI's `--nx-dur` and `--nx-dur-fast`; nexus-ui.css no longer has
/// those tokens, and the values stay.
pub const OPEN: Duration = Duration::from_millis(200);
pub const CLOSE: Duration = Duration::from_millis(150);
/// The curve, `cubic-bezier(0.22, 1, 0.36, 1)`, quick to respond and slow to settle: Nexus UI's former
/// `--nx-ease-out-soft`.
pub const EASE_OUT_SOFT: (f32, f32, f32, f32) = (0.22, 1.0, 0.36, 1.0);

/// The open motion: how long it takes and how far the window drops. With Reduce motion, only a short fade.
pub fn open(reduce: bool) -> (Duration, f64) {
    if reduce { (CLOSE, 0.0) } else { (OPEN, DROP) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduce_motion_keeps_only_a_short_fade() {
        assert_eq!(open(false), (OPEN, DROP));
        assert_eq!(open(true), (CLOSE, 0.0));
    }
}
