//! A cloud machine's note changes while no app of the person's is connected. The agents' `remember`, `edit` and `forget`
//! wait in the host's folder (`memory-queue.json`, `nexus_agent_memory::ChangeQueue`), so they outlive a host restart
//! and the machine's sleep. They go only when the machine is deleted.
//!
//! - The host answers the agents' `recall` from the copy ([`MemoryQueue::recall`]), never the app.
//! - The notes' copy shows the waiting changes at once. Each fresh copy from an app gets them on top
//!   ([`MemoryQueue::install`]), so a copy from an app that takes no changes hides none of them.
//! - The person's app takes them at its next connect, oldest first (`host_memory_changes`). A change goes only once the
//!   app said it is done with it.
//! - A change to a note that has a change waiting waits behind it, also while an app is connected: the app does not have
//!   that note yet, or has an older version of it.
//! - A retry names its change by the `operationId` its first call carried (D102). While that change waits, the retry
//!   gets the first answer and nothing is kept twice. Once the change has gone to the app, its outcome is unknown here:
//!   the retry is refused, never kept again.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use nexus_agent_memory::{ChangeQueue, CloudNotes, QueuedChange, Repository, Store, tools};
use nexus_workbench::memory::{OPERATION_ID, OPERATION_NEW};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::files::Paths;
use crate::server::{Peer, Server};

#[path = "memory_queue_ports.rs"]
pub(crate) mod ports;
use ports::{Changes, Disk, Files};

/// A session's agent and folder, by the session's id.
pub type SessionOf = Arc<dyn Fn(&str) -> Option<(String, PathBuf)> + Send + Sync>;

/// What a retry of a kept change is told once that change has left the queue.
/// What a retry is told when its operationId names another session's change, or another change.
pub(crate) const OTHER_CHANGE: &str =
    "That operationId names another change. Make this change again without operationId.";

pub(crate) const UNKNOWN_RETRY: &str = "The outcome of that change is unknown. Recall to check whether it was saved, then make it again without operationId if needed.";

pub struct MemoryQueue {
    queue: Box<dyn Changes>,
    /// Each waiting change's `operationId`, and the answer it got: `memory-queue.operations.json`.
    operations: PathBuf,
    /// Where [`Self::operations`] is read and written.
    disk: Arc<dyn Disk>,
    /// The notes' read-only copy, which the agents' `recall` reads.
    copy: Store,
    session: SessionOf,
    /// Held while the queue and the copy change, so both tell the same.
    held: Mutex<()>,
}

impl MemoryQueue {
    pub fn new(queue: PathBuf, copy: PathBuf, session: SessionOf) -> Self {
        let operations = queue.with_extension("operations.json");
        Self::on(
            Box::new(ChangeQueue::new(queue)),
            operations,
            Arc::new(Files),
            copy,
            session,
        )
    }

    /// The queue `queue`, with its records at `operations` on `disk`.
    fn on(
        queue: Box<dyn Changes>,
        operations: PathBuf,
        disk: Arc<dyn Disk>,
        copy: PathBuf,
        session: SessionOf,
    ) -> Self {
        Self {
            queue,
            operations,
            disk,
            copy: Store::new(copy),
            session,
            held: Mutex::default(),
        }
    }

    /// The queue in the host's folder, with the sessions in `sessions`.
    pub(crate) fn of_machine(paths: &Paths, sessions: nexus_workbench::store::Store) -> Self {
        let sessions = Mutex::new(sessions);
        let session = move |thread: &str| {
            let sessions = sessions.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let agent = sessions.thread(thread).ok()??.summary.agent.as_str().to_string();
            let folder = nexus_workbench::reader::folder(&sessions, thread).ok()?;
            Some((agent, folder.path))
        };
        let queue = Self::new(paths.memory_queue(), paths.memory_copy(), Arc::new(session));
        // A crash between a push and the copy's update left a kept change out of the copy.
        if let Err(error) = queue.repair() {
            eprintln!("nexus-host: the notes' copy shows the waiting changes at the next write: {error}");
        }
        queue
    }

    /// The queue in the host's folder `root`, for the app's copy alone: it knows no session.
    pub(crate) fn of_copy(root: &std::path::Path) -> Self {
        use crate::files::{MEMORY_COPY, MEMORY_QUEUE};
        Self::new(
            root.join(MEMORY_QUEUE),
            root.join(MEMORY_COPY),
            Arc::new(|_: &str| None),
        )
    }

    fn hold(&self) -> MutexGuard<'_, ()> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The answer to session `thread`'s write `message`, when it waits here. None: it goes to the app, which is
    /// `connected`.
    pub(crate) fn answer(&self, thread: &str, message: &Value, connected: bool) -> Option<Value> {
        let (name, arguments) = (&message["params"]["name"], &message["params"]["arguments"]);
        let name = name.as_str().unwrap_or_default();
        // Found before the lock: the repository takes a `git` call.
        let (agent, repository) = match (self.session)(thread) {
            Some((agent, folder)) if !connected => (agent, hosted(&folder)),
            Some((agent, _)) => (agent, None),
            None => ("agent".to_string(), None),
        };
        let _held = self.hold();
        let operation = arguments[OPERATION_ID].as_str();
        // The session's tools mark the operationId they made for this call. Any other is a retry.
        if let Some(operation) = operation
            && message["params"][OPERATION_NEW] != true
        {
            return Some(nexus_workbench::memory::kept(
                message,
                self.retried(operation, thread, name, arguments),
            ));
        }
        if connected {
            match self.has_waiting(arguments) {
                Ok(false) => return None,
                Ok(true) => {}
                // The app could change the note before a change that waits for it.
                Err(error) => {
                    return Some(nexus_workbench::memory::kept(
                        message,
                        Err(format!("The note was not saved: {error}")),
                    ));
                }
            }
        }
        let kept = self.keep(name, arguments, repository.as_ref(), (&agent, thread), operation);
        Some(nexus_workbench::memory::kept(message, kept))
    }

    /// A retry's answer: the first one while its change waits, else [`UNKNOWN_RETRY`]. Never kept again. The retry must
    /// be the same change from the same session: an operationId alone names nothing another call can claim.
    fn retried(&self, operation: &str, thread: &str, name: &str, arguments: &Value) -> Result<Value, String> {
        let known = self.operations().ok().and_then(|mut known| known.remove(operation));
        let Some(known) = known else {
            return Err(UNKNOWN_RETRY.to_string());
        };
        if known.thread != thread || known.tool != name || known.call != digest(arguments) {
            return Err(OTHER_CHANGE.to_string());
        }
        let waiting = self
            .queue
            .changes()
            .is_ok_and(|changes| changes.iter().any(|change| change.id == known.change));
        if waiting {
            Ok(known.answer)
        } else {
            Err(UNKNOWN_RETRY.to_string())
        }
    }

    fn operations(&self) -> std::io::Result<BTreeMap<String, Operation>> {
        match self.disk.read(&self.operations) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(std::io::Error::other),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(error),
        }
    }

    /// Records `operation` before its change is queued, and drops the records of changes no longer waiting. The record
    /// is on disk before the change is: a crash in between, of the host or the machine, leaves a record with no change,
    /// and its retry is refused as unknown, never kept twice.
    fn record(&self, operation: &str, record: Operation) -> std::io::Result<()> {
        let mut known = self.waiting_records()?;
        known.insert(operation.to_string(), record);
        self.save(&known)
    }

    /// The records of the changes that still wait. Records that do not read are an error, never taken as none: a save
    /// over them would erase other changes' records.
    fn waiting_records(&self) -> std::io::Result<BTreeMap<String, Operation>> {
        let waiting: Vec<_> = self.queue.changes()?.into_iter().map(|change| change.id).collect();
        let mut known = self.operations()?;
        known.retain(|_, known| waiting.contains(&known.change));
        Ok(known)
    }

    /// Drops the records of changes no longer waiting.
    fn prune(&self) -> std::io::Result<()> {
        let known = self.waiting_records()?;
        if self.operations().is_ok_and(|before| before.len() == known.len()) {
            return Ok(());
        }
        self.save(&known)
    }

    /// Writes the records and syncs them to the disk, file and folder, so a machine crash keeps them.
    fn save(&self, known: &BTreeMap<String, Operation>) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(known).map_err(std::io::Error::other)?;
        let partial = self.operations.with_extension("partial");
        self.disk.create(&partial, &bytes)?;
        self.disk.sync(&partial)?;
        self.disk.rename(&partial, &self.operations)?;
        if let Some(folder) = self.operations.parent() {
            self.disk.sync_folder(folder)?;
        }
        Ok(())
    }

    /// The answer to session `thread`'s `recall` `message`: the copy, with the changes that wait on top, as the session
    /// would read it in its own folder. The host answers it whether or not an app is connected. A session the host
    /// can't find gets an error with no result, so it reads the copy itself, as before.
    pub(crate) fn recall(&self, thread: &str, message: &Value) -> Value {
        let Some((agent, folder)) = (self.session)(thread) else {
            return json!({"jsonrpc": "2.0", "id": message["id"],
                          "error": {"code": -32602, "message": "this machine has no such session"}});
        };
        let session = tools::Session::on_copy(self.copy.clone(), &folder, agent, thread.to_string());
        let _held = self.hold();
        nexus_workbench::memory::kept(message, session.call("recall", &message["params"]["arguments"]))
    }

    /// Whether the note that `arguments` name has a change waiting. Changes that do not read are an error, never taken
    /// as none.
    fn has_waiting(&self, arguments: &Value) -> std::io::Result<bool> {
        let Some(id) = arguments["id"].as_str() else {
            return Ok(false);
        };
        let changes = self.queue.changes()?;
        Ok(changes
            .iter()
            .any(|change| change.note().to_string().eq_ignore_ascii_case(id.trim())))
    }

    fn keep(
        &self,
        name: &str,
        arguments: &Value,
        repository: Option<&Repository>,
        session: (&str, &str),
        operation: Option<&str>,
    ) -> Result<Value, String> {
        let failed = |error: std::io::Error| format!("The note was not saved: {error}");
        let shown = self.copy.copied_notes().map_err(failed)?;
        let change = QueuedChange::from_call(name, arguments, &shown.notes, repository, session)?;
        let answer = json!({ "id": change.note(), "kept": tools::QUEUED });
        // The record first: a retry may never find its change waiting with no record of it.
        if let Some(operation) = operation {
            let (_, thread) = session;
            let record = Operation {
                change: change.id,
                answer: answer.clone(),
                thread: thread.to_string(),
                tool: name.to_string(),
                call: digest(arguments),
            };
            self.record(operation, record).map_err(failed)?;
        }
        if let Err(error) = self.queue.push(change.clone()) {
            if let Err(error) = self.prune() {
                eprintln!("nexus-host: a refused change's record stays until the next write: {error}");
            }
            return Err(error);
        }
        // On disk from here: the change is kept. The copy takes every waiting change on top, so it also shows one that a
        // crash or a failed update left out. While the queue does not read, it takes this one alone.
        let waiting = self.queue.changes().unwrap_or_else(|error| {
            eprintln!("nexus-host: the notes' copy shows only the newest kept change: {error}");
            vec![change]
        });
        if let Err(error) = self.show(shown, &waiting) {
            eprintln!("nexus-host: the notes' copy does not show a kept change yet: {error}");
        }
        Ok(answer)
    }

    /// Makes the copy `notes` with `changes` on top.
    fn show(&self, notes: CloudNotes, changes: &[QueuedChange]) -> std::io::Result<()> {
        self.copy.install_copy(&notes.with_queued(changes))
    }

    /// The app sent the fresh copy `notes`: the copy is it, with what still waits on top. While the waiting changes do
    /// not read, the copy is the app's alone: a copy that withdraws notes always takes effect. The changes stay on disk,
    /// still go to the app, and show again at the next write or [`Self::repair`].
    pub(crate) fn install(&self, notes: CloudNotes) -> std::io::Result<()> {
        let _held = self.hold();
        let changes = self.queue.changes().unwrap_or_else(|error| {
            eprintln!("nexus-host: the app's notes' copy shows no waiting change yet: {error}");
            Vec::new()
        });
        self.show(notes, &changes)
    }

    /// Puts every waiting change on top of the copy again. Showing a change twice changes nothing.
    pub(crate) fn repair(&self) -> std::io::Result<()> {
        let _held = self.hold();
        let changes = self.queue.changes()?;
        if changes.is_empty() {
            return Ok(());
        }
        self.show(self.copy.copied_notes()?, &changes)
    }

    /// Removes the change the app is done with, if any, and answers the oldest one left.
    fn next(&self, done: Option<nexus_agent_memory::Uuid>) -> std::io::Result<Option<QueuedChange>> {
        let _held = self.hold();
        if let Some(done) = done {
            self.queue.done(done)?;
            if let Err(error) = self.prune() {
                eprintln!("nexus-host: the record of a change the app took stays until the next write: {error}");
            }
        }
        Ok(self.queue.changes()?.into_iter().next())
    }
}

/// The repository at `folder`, when its origin is a hosted one: the only kind the person's app can name too.
fn hosted(folder: &std::path::Path) -> Option<Repository> {
    Repository::discover(folder).filter(|repository| repository.key().starts_with("remote:"))
}

/// A waiting change's `operationId` record: the change, the answer it got, and the call that made it. It holds no
/// note text: the call is kept as its digest, and the answer names only the note. It goes with its change.
#[derive(Serialize, Deserialize)]
struct Operation {
    change: nexus_agent_memory::Uuid,
    answer: Value,
    thread: String,
    tool: String,
    /// [`digest`] of the call's arguments.
    call: String,
}

/// The SHA-256 of `arguments`, with every object's keys in order, so the same call gives the same digest.
fn digest(arguments: &Value) -> String {
    use sha2::{Digest as _, Sha256};
    fn sorted(value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                let mut keys: Vec<_> = map.keys().collect();
                keys.sort();
                Value::Object(keys.into_iter().map(|key| (key.clone(), sorted(&map[key]))).collect())
            }
            Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
            other => other.clone(),
        }
    }
    let bytes = serde_json::to_vec(&sorted(arguments)).expect("JSON");
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `host_memory_changes`' arguments.
#[derive(Deserialize)]
struct Taken {
    #[serde(default)]
    done: Option<nexus_agent_memory::Uuid>,
}

impl Server {
    /// This cloud machine's waiting note changes. None on any other host.
    pub(crate) fn memory_queue(&self) -> Option<Arc<MemoryQueue>> {
        self.app_tools()?.relay.as_ref()?.memory_queue()
    }

    /// `host_memory_changes` (`nexus_workbench::provision::MEMORY_CHANGES_CALL`). Only the owner's app takes the changes:
    /// it comes through Gateway's relay, which lets no one else in. A process on the machine, such as an agent that read
    /// the host's token, does not.
    pub(crate) async fn memory_changes(&self, args: Value, peer: Peer) -> Result<Value, String> {
        if peer != Peer::Relayed {
            return Err("Only the owner's Nexus app takes this machine's note changes.".into());
        }
        let relay = self.app_tools().and_then(|tools| tools.relay.clone());
        let (relay, queue) = relay
            .and_then(|relay| relay.memory_queue().map(|queue| (relay, queue)))
            .ok_or("This Nexus host keeps no note changes.")?;
        let taken: Taken = serde_json::from_value(args).map_err(|error| format!("Not a note change: {error}."))?;
        let next = nexus_task::spawn_blocking(move || queue.next(taken.done))
            .await
            .map_err(|error| format!("Reading the note changes stopped: {error}"))?
            .map_err(|error| format!("Could not read the note changes: {error}"))?;
        Ok(json!({ "scope": relay.scope(), "next": next }))
    }
}

#[cfg(test)]
#[path = "memory_queue_fakes.rs"]
mod fakes;

#[cfg(test)]
#[path = "memory_queue_tests.rs"]
mod tests;
