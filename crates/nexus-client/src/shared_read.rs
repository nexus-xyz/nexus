//! Reads that every caller in one app shares. Nexus Desktop reads the organization's settings from many places: each
//! window's Agents tab and side chat, every session start, the sync engine and the team views. Each read used to be its
//! own call, so one person spent their rate limit on the same answer many times a minute.
//!
//! A path listed in [`SHARED`] is read once for every client of the same credential on the same Gateway in this process.
//! The answer stands for the path's time. Callers that ask while a read is out wait for it, instead of sending their
//! own. A successful write or a write that returns 412 drops the shared answer for that path.
//! A read already in flight still returns its answer to its caller. The cache skips that answer and failed reads.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::client::Exchange;

/// The shared reads, and how long each answer stands. The organization's settings change rarely; an admin's change
/// reaches every app within this time. The sync engine keeps its own copy at most as long again
/// (`SETTINGS_MAX_AGE` in `nexus-workbench`), so the content policy is still followed within a minute.
pub(crate) const SHARED: &[(&str, Duration)] = &[(crate::team::ORG_SETTINGS, Duration::from_secs(30))];

/// The time `path`'s answer stands, when it is a shared read. A query makes it another read.
fn stands(path: &str) -> Option<Duration> {
    SHARED.iter().find(|(shared, _)| *shared == path).map(|(_, time)| *time)
}

/// Whether a write answering `status` drops the shared answer: a success changed the resource, and a 412 means the
/// caller's version is stale.
fn invalidates(status: u16) -> bool {
    (200..300).contains(&status) || status == 412
}

/// One shared path of one credential: the answer kept, and the one read out at a time.
#[derive(Debug, Default)]
struct Slot {
    /// Held while a read is out: a second caller waits for it.
    reading: tokio::sync::Mutex<()>,
    /// The time of the last read and its answer.
    kept: Mutex<Option<(Instant, Exchange)>>,
    /// Each successful write or 412 invalidates reads in flight.
    generation: AtomicU64,
}

impl Slot {
    fn fresh(&self, time: Duration) -> Option<Exchange> {
        let kept = self.kept.lock().unwrap_or_else(|p| p.into_inner());
        kept.as_ref()
            .filter(|(at, _)| at.elapsed() < time)
            .map(|(_, answer)| answer.clone())
    }
}

/// The shared reads of one credential on one Gateway in this process ([`SharedReads::of`]).
#[derive(Debug, Clone, Default)]
pub(crate) struct SharedReads(Arc<Mutex<HashMap<String, Arc<Slot>>>>);

/// Whose reads are shared: the Gateway, the credential, and the headers each call sends.
type Sharer = (String, String, String);

impl SharedReads {
    /// The shared reads of `api_key` on Gateway `base`, for clients that send the same `headers` with each call: a header
    /// can change what Gateway answers. A client without a credential shares nothing with others.
    pub(crate) fn of(base: &str, api_key: Option<&str>, headers: &[(String, String)]) -> SharedReads {
        static ALL: std::sync::OnceLock<Mutex<HashMap<Sharer, SharedReads>>> = std::sync::OnceLock::new();
        let Some(api_key) = api_key else {
            return SharedReads::default();
        };
        let mut sent: Vec<String> = headers
            .iter()
            .map(|(name, value)| format!("{}: {value}", name.to_ascii_lowercase()))
            .collect();
        sent.sort();
        let mut all = ALL
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        all.entry((base.to_string(), api_key.to_string(), sent.join("\n")))
            .or_default()
            .clone()
    }

    fn slot(&self, path: &str) -> Arc<Slot> {
        let mut slots = self.0.lock().unwrap_or_else(|p| p.into_inner());
        slots.entry(path.to_string()).or_default().clone()
    }

    /// `GET path`: the kept answer while it stands, else the answer of the read that is out, else `read()`'s. None when
    /// `path` is not a shared read: the caller sends its own.
    pub(crate) async fn read<F, E>(&self, path: &str, read: impl FnOnce() -> F) -> Option<Result<Exchange, E>>
    where
        F: Future<Output = Result<Exchange, E>>,
    {
        let time = stands(path)?;
        let slot = self.slot(path);
        if let Some(answer) = slot.fresh(time) {
            return Some(Ok(answer));
        }
        let _reading = slot.reading.lock().await;
        // The read this caller waited for may have answered.
        if let Some(answer) = slot.fresh(time) {
            return Some(Ok(answer));
        }
        let generation = slot.generation.load(Ordering::SeqCst);
        let answer = read().await;
        if let Ok(exchange) = &answer
            && (200..300).contains(&exchange.status)
        {
            // Check under the same lock that invalidates the answer in `wrote`.
            let mut kept = slot.kept.lock().unwrap_or_else(|p| p.into_inner());
            if generation == slot.generation.load(Ordering::SeqCst) {
                *kept = Some((Instant::now(), exchange.clone()));
            }
        }
        Some(answer)
    }

    /// A successful write changes the resource. A 412 means the caller's version is stale.
    pub(crate) fn wrote(&self, path: &str, status: u16) {
        if stands(path).is_none() || !invalidates(status) {
            return;
        }
        let slot = self.slot(path);
        let mut kept = slot.kept.lock().unwrap_or_else(|p| p.into_inner());
        slot.generation.fetch_add(1, Ordering::SeqCst);
        *kept = None;
    }
}

#[cfg(test)]
#[path = "shared_read_tests.rs"]
mod tests;
