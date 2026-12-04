//! The device directory (`GET /v1/devices`) and the organization's settings (`GET /v1/orgs/settings`), kept between
//! reads.
//!
//! The directory's cache serves only the device link and its host's bookkeeping (who this computer is, whether a phone
//! may link). Every fresh read refreshes it. It stands [`MAX_AGE`], or [`LINKED_MAX_AGE`] while a phone is linked, and a
//! device it does not know reads it again. The mailbox, key preparation and presence never use it: they verify a
//! directory read from Gateway each time, so a revocation made on another device takes effect at their next read.
//!
//! The settings carry the content policy, so they stand only [`SETTINGS_MAX_AGE`]: an organization that keeps content
//! on the computer is followed within a minute by uploads and by the link's watches.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;

/// How long the directory's answer stands for the device link.
pub(crate) const MAX_AGE: Duration = Duration::from_secs(10 * 60);
/// How long it stands while a phone is linked: a phone revoked elsewhere is dropped within it.
pub(crate) const LINKED_MAX_AGE: Duration = Duration::from_secs(60);
/// How long the organization's settings stand.
pub(crate) const SETTINGS_MAX_AGE: Duration = Duration::from_secs(60);
/// The shortest time between two reads an unknown device asks for.
pub(crate) const UNKNOWN_EVERY: Duration = Duration::from_secs(30);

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
        fresh(&self.settings, SETTINGS_MAX_AGE)
    }

    pub(crate) fn keep_settings(&self, answer: &Value) {
        keep(&self.settings, answer);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_stand_while_fresh() {
        let cache = Cache::default();
        assert!(cache.devices().is_none() && cache.settings().is_none());
        cache.keep_devices(&serde_json::json!({"devices": []}));
        cache.keep_settings(&serde_json::json!({"sessionContent": "user"}));
        assert!(cache.devices().is_some() && cache.settings().is_some());
        assert!(
            SETTINGS_MAX_AGE <= Duration::from_secs(60),
            "the content policy is followed within a minute"
        );
        assert!(cache.may_refresh());
        assert!(
            !cache.may_refresh(),
            "an unknown device reads the directory at most every 30 s"
        );
    }
}
