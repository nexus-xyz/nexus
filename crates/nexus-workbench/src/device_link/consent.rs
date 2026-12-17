//! "Enable Remote control on this computer?": asked once per account on each computer while the session server switch
//! is on ([`crate::Config::session_server`]). The answer stays on this computer. Only the person's answer here sets it:
//! no Gateway answer reads or writes it, so Gateway can never start this computer's `serve` socket by itself.
//!
//! A yes needs a sign-in within the last 18 hours, so a stolen old sign-in cannot agree for the person. It turns
//! Remote control on; the Remote control switch still turns it off. The `serve` socket opens only while the switch is
//! on, the answer is yes and Remote control is on ([`Workbench::serves_sessions`]).

use crate::session_sync::Backend;
use crate::session_sync::control::Settings;
use crate::{Result, Workbench};

/// How recent a sign-in must be for a yes.
pub const FRESH_SIGN_IN_MS: i64 = 18 * 60 * 60 * 1000;
/// How far ahead of this computer's clock a sign-in time may be and still count.
const CLOCK_SLACK_MS: i64 = 60_000;

/// Why a yes was refused: the last sign-in is older than 18 hours, or unknown.
pub const SIGN_IN_AGAIN: &str = "Sign in again first: Remote control asks for a sign-in within the last 18 hours.";
const NOT_ASKED: &str = "This computer does not ask about Remote control.";
const UNAVAILABLE: &str = "Remote control needs encrypted session sync and a paired, trusted computer.";

/// Whether a sign-in at `signed_in_at` (Unix ms, this computer's clock) is recent enough at `now` for a yes.
pub fn sign_in_fresh(signed_in_at: Option<i64>, now: i64) -> bool {
    signed_in_at.is_some_and(|at| at <= now.saturating_add(CLOCK_SLACK_MS) && now.saturating_sub(at) < FRESH_SIGN_IN_MS)
}

/// Whether the app asks the question by itself, after a sign-in or at start: the switch is on, Remote control is
/// available here, and the person has not answered on this computer. Settings › Devices still changes an answer.
pub fn asks(settings: &Settings) -> bool {
    settings.session_server && settings.available && settings.consent.is_none()
}

impl Workbench {
    /// The person's answer on this computer, for `backend`'s account. None: not asked yet.
    pub(crate) fn remote_control_consent(&self, backend: &dyn Backend) -> Option<bool> {
        self.store().remote_control_consent(backend.identity()).ok().flatten()
    }

    /// Whether this computer may hold its `serve` socket to Gateway for `backend`'s account: the session server switch
    /// is on, the person said yes here, and Remote control is on.
    pub fn serves_sessions(&self, backend: &dyn Backend) -> bool {
        self.session_server()
            && self.remote_control_consent(backend) == Some(true)
            && self
                .store()
                .control_enabled_in(backend.identity(), backend.device_trust())
                .unwrap_or(false)
    }

    /// Keeps the person's answer to "Enable Remote control on this computer?". `signed_in_at` is when the app last
    /// signed in, by this computer's clock: a yes needs one within [`FRESH_SIGN_IN_MS`]. A yes turns Remote control on;
    /// a no leaves the switch as it is.
    pub fn answer_remote_control(&self, accept: bool, signed_in_at: Option<i64>) -> Result<Settings> {
        if !self.session_server() {
            return Err(NOT_ASKED.to_string());
        }
        let backend = self.inner.host.session_sync().ok_or(UNAVAILABLE)?;
        if !self.persistent() || !backend.supports_control() || !self.sync_current(backend.as_ref()) {
            return Err(UNAVAILABLE.to_string());
        }
        let now = crate::now_ms();
        if accept && !sign_in_fresh(signed_in_at, now) {
            return Err(SIGN_IN_AGAIN.to_string());
        }
        let identity = backend.identity();
        self.store().set_remote_control_consent(identity, accept, now)?;
        if accept {
            self.store().set_control_enabled(identity, true)?;
        }
        self.code_control()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_yes_needs_a_sign_in_within_eighteen_hours() {
        let now = 1_800_000_000_000;
        assert!(!sign_in_fresh(None, now), "no sign-in known");
        assert!(sign_in_fresh(Some(now - 1000), now));
        assert!(sign_in_fresh(Some(now - FRESH_SIGN_IN_MS + 1), now));
        assert!(!sign_in_fresh(Some(now - FRESH_SIGN_IN_MS), now), "18 hours old");
        assert!(sign_in_fresh(Some(now + 30_000), now), "a clock a little behind");
        assert!(!sign_in_fresh(Some(now + 10 * 60_000), now), "a time from the future");
    }
}
