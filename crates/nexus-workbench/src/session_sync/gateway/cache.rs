//! The device directory (`GET /v1/devices`) and the organization's settings (`GET /v1/orgs/settings`), kept between
//! reads. An answer is read again after [`MAX_AGE`], or after [`LINKED_MAX_AGE`] for the directory while a phone is
//! linked, when a device the cache does not know signs something, and when this computer changes trust itself. No pass
//! reads them again on its own.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;

/// How long an answer stands.
pub(crate) const MAX_AGE: Duration = Duration::from_secs(10 * 60);
/// How long the directory stands while a phone is linked: a phone revoked elsewhere is dropped within it.
pub(crate) const LINKED_MAX_AGE: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct Cache {
    devices: Mutex<Option<(Instant, Value)>>,
    settings: Mutex<Option<(Instant, Value)>>,
    linked: AtomicBool,
    unknown: Mutex<Option<Instant>>,
}

fn fresh(slot: &Mutex<Option<(Instant, Value)>>, max_age: Duration) -> Option<Value> {
    slot.lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .filter(|(at, _)| at.elapsed() < max_age)
        .map(|(_, answer)| answer.clone())
}

fn keep(slot: &Mutex<Option<(Instant, Value)>>, answer: &Value) {
    *slot.lock().unwrap_or_else(|p| p.into_inner()) = Some((Instant::now(), answer.clone()));
}

impl Cache {
    pub(crate) fn devices(&self) -> Option<Value> {
        let max_age = if self.linked.load(Ordering::SeqCst) {
            LINKED_MAX_AGE
        } else {
            MAX_AGE
        };
        fresh(&self.devices, max_age)
    }

    pub(crate) fn keep_devices(&self, answer: &Value) {
        keep(&self.devices, answer);
    }

    pub(crate) fn settings(&self) -> Option<Value> {
        fresh(&self.settings, MAX_AGE)
    }

    pub(crate) fn keep_settings(&self, answer: &Value) {
        keep(&self.settings, answer);
    }

    /// Both answers are read again next time.
    pub(crate) fn forget(&self) {
        *self.devices.lock().unwrap_or_else(|p| p.into_inner()) = None;
        *self.settings.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }

    /// Only the directory is read again next time.
    pub(crate) fn forget_devices(&self) {
        *self.devices.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }

    pub(crate) fn linked(&self, linked: bool) {
        self.linked.store(linked, Ordering::SeqCst);
    }

    /// Whether an unknown device may make the directory be read again now: at most once in [`UNKNOWN_EVERY`], so a
    /// stranger cannot make this computer read it on every try.
    pub(crate) fn may_refresh(&self) -> bool {
        let mut last = self.unknown.lock().unwrap_or_else(|p| p.into_inner());
        if last.is_some_and(|at| at.elapsed() < UNKNOWN_EVERY) {
            return false;
        }
        *last = Some(Instant::now());
        true
    }
}

/// The shortest time between two reads an unknown device asks for.
pub(crate) const UNKNOWN_EVERY: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_stand_until_forgotten() {
        let cache = Cache::default();
        assert!(cache.devices().is_none());
        cache.keep_devices(&serde_json::json!({"devices": []}));
        cache.keep_settings(&serde_json::json!({"sessionContent": "user"}));
        assert!(cache.devices().is_some() && cache.settings().is_some());
        cache.forget_devices();
        assert!(cache.devices().is_none() && cache.settings().is_some());
        cache.forget();
        assert!(cache.settings().is_none());
    }
}
