//! Which of the person's apps holds each session: the app that started its last turn, its first one included. A
//! cloud session's note writes go to that app alone ([`crate::app_relay`]), and the changes kept while it was away wait
//! for it ([`crate::memory_queue`]). Another app of the same person may have shared memory off, or another store.
//!
//! An app names itself in its hello (`app`), with an id it keeps in its own data folder. A session no app named, such
//! as one an older app started, has no holder: its writes go to the first app that answers, as before.
//!
//! On a cloud machine the record is kept in the host's folder (`session-apps.json`), so it outlives a host restart and
//! the machine's sleep. It holds session ids and app ids only.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// The person's calls that start a turn in a session the call names (`threadId`) or answers (`id`). An agent's
/// message to another session (`wb_send_as_session`) is no app's.
pub(crate) const HOLDING_CALLS: [&str; 3] = ["wb_send", "wb_send_files", "wb_thread_create"];

/// The session a holding call `call` is about, from the session it names (its `threadId`) or its answer. None for any
/// other call.
pub(crate) fn held_session(call: &str, named: &serde_json::Value, answer: &serde_json::Value) -> Option<String> {
    if !HOLDING_CALLS.contains(&call) {
        return None;
    }
    let id = match call {
        "wb_thread_create" => &answer["id"],
        _ => named,
    };
    id.as_str().filter(|id| !id.is_empty()).map(str::to_string)
}

#[derive(Clone, Default)]
pub struct SessionApps(Arc<Inner>);

#[derive(Default)]
struct Inner {
    held: Mutex<BTreeMap<String, String>>,
    /// Where the record is kept. None: in memory only (a host that is no cloud machine, a test).
    file: OnceLock<PathBuf>,
}

impl SessionApps {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, String>> {
        self.0.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Keeps the record in `file` from now on, starting from what it holds. A file that does not read starts empty:
    /// its sessions' writes then go to the first app that answers until an app starts a turn in them.
    pub fn keep_in(&self, file: PathBuf) {
        let read = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<BTreeMap<String, String>>(&bytes).ok());
        if let Some(read) = read {
            let mut held = self.lock();
            for (session, app) in read {
                held.entry(session).or_insert(app);
            }
        }
        let _ = self.0.file.set(file);
    }

    /// App `app` started a turn in `session`: it holds it now.
    pub fn held(&self, session: &str, app: &str) {
        let mut held = self.lock();
        if held.get(session).map(String::as_str) == Some(app) {
            return;
        }
        held.insert(session.to_string(), app.to_string());
        if let Some(file) = self.0.file.get() {
            let bytes = serde_json::to_vec(&*held).unwrap_or_default();
            let partial = file.with_extension("partial");
            let saved = std::fs::write(&partial, bytes).and_then(|()| std::fs::rename(&partial, file));
            if let Err(error) = saved {
                eprintln!("nexus-host: which app holds a session is kept until the host stops only: {error}");
            }
        }
    }

    /// The app that holds `session`, if one does.
    pub fn of(&self, session: &str) -> Option<String> {
        self.lock().get(session).cloned()
    }

    /// Whether app `app` (None: one that named none) takes what `session` kept while its app was away: the session is
    /// its own, or no app holds it.
    pub fn takes(&self, app: Option<&str>, session: &str) -> bool {
        self.of(session).is_none_or(|holder| Some(holder.as_str()) == app)
    }
}

#[cfg(test)]
#[path = "session_apps_tests.rs"]
mod tests;
