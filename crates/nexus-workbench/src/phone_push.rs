//! What this computer tells Gateway about the person, so Gateway holds pushes to their phones while they are here: the
//! presence it reports (`PUT /v1/notifications/phone-push/presence`, [`Presence`]). A 404 or 503 (an older Gateway, or
//! no push service there) stops the calls for an hour ([`Pause`]).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

/// How long a 404 or 503 stops the calls.
pub const PAUSE: Duration = Duration::from_secs(60 * 60);

/// The body of `PUT /v1/notifications/phone-push/presence`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Presence {
    pub computer_id: String,
    pub active: bool,
}

/// Whether `error` stops the calls for [`PAUSE`]: Gateway has no such route (404), or no push service (503).
pub fn pauses(error: &nexus_client::Error) -> bool {
    matches!(error, nexus_client::Error::Core(core) if matches!(core.status, 404 | 503))
}

/// When the calls may start again after a 404 or 503.
#[derive(Debug, Default)]
pub struct Pause(Mutex<Option<Instant>>);

impl Pause {
    /// Whether the calls stay stopped at `now`.
    pub fn holds(&self, now: Instant) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some_and(|until| now < until)
    }

    /// Notes a failed call at `now`. True when it stops the calls ([`pauses`]).
    pub fn failed(&self, error: &nexus_client::Error, now: Instant) -> bool {
        if !pauses(error) {
            return false;
        }
        *self.0.lock().unwrap_or_else(|p| p.into_inner()) = Some(now + PAUSE);
        true
    }
}

#[cfg(test)]
#[path = "phone_push_tests.rs"]
mod tests;
