//! What the system audio stream's state is, read from the tap's callbacks, without Core Audio.
//!
//! macOS has no call that says whether the person allowed system audio recording. The tap's aggregate device starts
//! either way; refused, it delivers silence. So the stream reads as quiet after [`QUIET_AFTER`] of exact silence, and
//! the pill points to System Settings. A tap whose callbacks stop for [`DEAD_AFTER`] has died (an output device went
//! away, or Core Audio restarted): system audio is off for the rest of the capture, and the microphone goes on.

use std::time::{Duration, Instant};

use crate::capture::{System, SystemOff};

/// Exact silence this long reads as quiet.
pub const QUIET_AFTER: Duration = Duration::from_secs(10);
/// No callback this long means the tap died.
pub const DEAD_AFTER: Duration = Duration::from_secs(3);

/// The first macOS with process taps.
pub const TAPS_SINCE: (u64, u64) = (14, 2);

/// Whether macOS `major.minor` has process taps.
pub fn taps_supported(major: u64, minor: u64) -> bool {
    (major, minor) >= TAPS_SINCE
}

/// Whether this Mac has process taps. Not a Mac: no.
pub fn this_mac_supports_taps() -> bool {
    #[cfg(target_os = "macos")]
    {
        let version = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
        taps_supported(version.majorVersion as u64, version.minorVersion as u64)
    }
    #[cfg(not(target_os = "macos"))]
    false
}

/// The tap's callbacks, watched.
#[derive(Debug)]
pub struct Watch {
    started: Instant,
    last_callback: Option<Instant>,
    last_sound: Option<Instant>,
    shown: System,
}

impl Watch {
    pub fn new(now: Instant) -> Watch {
        Watch {
            started: now,
            last_callback: None,
            last_sound: None,
            shown: System::Opening,
        }
    }

    /// One callback with its samples.
    pub fn heard(&mut self, now: Instant, samples: &[f32]) {
        self.last_callback = Some(now);
        if samples.iter().any(|sample| *sample != 0.) {
            self.last_sound = Some(now);
        }
    }

    /// The stream's state at `now`, when it changed since the last check.
    pub fn check(&mut self, now: Instant) -> Option<System> {
        if matches!(self.shown, System::Off(_)) {
            return None;
        }
        let state = match (self.last_callback, self.last_sound) {
            (Some(called), _) if now.duration_since(called) >= DEAD_AFTER => System::Off(SystemOff::Died),
            (None, _) if now.duration_since(self.started) >= DEAD_AFTER => System::Off(SystemOff::Refused),
            (None, _) => System::Opening,
            (Some(_), Some(sound)) if now.duration_since(sound) < QUIET_AFTER => System::On,
            (Some(_), sound) if now.duration_since(sound.unwrap_or(self.started)) >= QUIET_AFTER => System::Quiet,
            // Callbacks, no sound yet, and not for long: as it was.
            (Some(_), _) => self.shown,
        };
        (state != self.shown).then(|| {
            self.shown = state;
            state
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn process_taps_start_at_macos_14_2() {
        assert!(!taps_supported(13, 6));
        assert!(!taps_supported(14, 1));
        assert!(taps_supported(14, 2));
        assert!(taps_supported(15, 0));
        assert!(taps_supported(26, 1));
    }

    #[test]
    fn sound_turns_the_stream_on_and_long_silence_makes_it_quiet() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        assert_eq!(watch.check(start), None, "still opening");
        watch.heard(start + S, &[0., 0.]);
        assert_eq!(watch.check(start + S), None);
        watch.heard(start + S * 2, &[0., 0.1]);
        assert_eq!(watch.check(start + S * 2), Some(System::On));
        for second in 3..12 {
            watch.heard(start + S * second, &[0.; 4]);
        }
        assert_eq!(watch.check(start + S * 11), None, "nine silent seconds");
        watch.heard(start + S * 12, &[0.; 4]);
        assert_eq!(watch.check(start + S * 12), Some(System::Quiet));
        watch.heard(start + S * 13, &[0.2]);
        assert_eq!(watch.check(start + S * 13), Some(System::On));
    }

    #[test]
    fn a_tap_that_never_calls_back_reads_as_refused() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        assert_eq!(watch.check(start + S * 3), Some(System::Off(SystemOff::Refused)));
        watch.heard(start + S * 4, &[0.5]);
        assert_eq!(watch.check(start + S * 4), None, "off stays off");
    }

    #[test]
    fn a_tap_whose_callbacks_stop_mid_meeting_has_died() {
        let start = Instant::now();
        let mut watch = Watch::new(start);
        watch.heard(start, &[0.3]);
        assert_eq!(watch.check(start), Some(System::On));
        assert_eq!(watch.check(start + S * 2), None);
        assert_eq!(watch.check(start + S * 3), Some(System::Off(SystemOff::Died)));
        assert_eq!(watch.check(start + S * 9), None);
    }
}
