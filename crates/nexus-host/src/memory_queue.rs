//! A cloud machine's note changes while no app of the person's is connected. The agents' `remember`, `edit` and `forget`
//! wait in the host's folder (`memory-queue.json`, `nexus_agent_memory::ChangeQueue`), so they outlive a host restart
//! and the machine's sleep. They go only when the machine is deleted.
//!
//! - The host answers the agents' `recall` from the copy ([`MemoryQueue::recall`]), never the app.
//! - The notes' copy shows the waiting changes at once. Each fresh copy from an app gets them on top
//!   ([`MemoryQueue::install`]), so a copy from an app that takes no changes hides none of them. A copy that may miss
//!   some (the host stopped after a push, or the queue did not read) is marked stale, and the next `recall` puts them
//!   back on top ([`MemoryQueue::repair`]). No file but the copy holds note text.
//! - The person's app takes them at its next connect, oldest first (`host_memory_changes`). A change goes only once the
//!   app said it is done with it. A change of a session that an app holds waits for that app ([`crate::session_apps`]).
//! - A change to a note that has a change waiting waits behind it, also while an app is connected: the app does not have
//!   that note yet, or has an older version of it.
//! - A retry names its change by the `operationId` its first call carried (D102). While that change waits, the retry
//!   gets the first answer and nothing is kept twice. Once the change has gone to the app, its outcome is unknown here:
//!   the retry is refused, never kept again.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use nexus_agent_memory::{ChangeQueue, CloudNotes, PushError, QueuedChange, Repository, Store, tools};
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

/// What a write is told while the notes' copy misses changes and cannot get them yet.
pub(crate) const STALE_COPY: &str = "The note was not saved: this machine's copy of the notes is out of date and could not be brought up to date. Try again in a moment.";

/// What `recall` is told while the app's withdrawal of the notes has not taken effect on this machine.
pub(crate) const WITHDRAWING: &str =
    "Shared memory was turned off for this session, and this machine is still removing its copy of the notes.";

/// Why the notes' copy may miss waiting changes, and so what a repair puts on top (`memory-queue.stale`). It names
/// changes by id only.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Stale {
    /// These changes were queued and may not show yet: the host stopped between the push and the copy.
    Pending(Vec<nexus_agent_memory::Uuid>),
    /// The copy is the app's alone, or a copy from the app did not finish: every waiting change goes on top.
    All,
    /// The app sent an empty copy (sharing turned off): every waiting change goes on no notes at all. It covers the
    /// copies up to generation `upto` ([`nexus_agent_memory::CopyMark::generation`]), never one the app sent after it
    /// (#2353). None: every copy, as a mark that does not read or that an older host wrote.
    Withdrawn {
        #[serde(default)]
        upto: Option<u64>,
    },
}

impl Stale {
    /// The strictest mark: a withdrawal of every copy.
    const WITHDRAWN: Stale = Stale::Withdrawn { upto: None };
}

pub(crate) const UNKNOWN_RETRY: &str = "The outcome of that change is unknown. Recall to check whether it was saved, then make it again without operationId if needed.";

pub struct MemoryQueue {
    queue: Box<dyn Changes>,
    /// Each waiting change's `operationId`, and the answer it got: `memory-queue.operations.json`.
    operations: PathBuf,
    /// Where [`Self::operations`] is read and written.
    disk: Arc<dyn Disk>,
    /// The notes' read-only copy, which the agents' `recall` reads.
    copy: Store,
    /// Its stale mark, `memory-queue.stale`, beside the records: while it is there, the copy may miss waiting changes.
    stale: PathBuf,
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
            stale: operations.with_file_name("memory-queue.stale"),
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
        Self::new(paths.memory_queue(), paths.memory_copy(), Arc::new(session))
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
        if connected && !self.has_waiting(name, arguments) {
            return None;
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
            // The copy shows the change before the retry is told it was kept.
            self.repair();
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
        self.write_synced(&self.operations, &bytes)
    }

    /// Replaces `path` with `bytes`, synced to the disk, file and folder.
    fn write_synced(&self, path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
        let partial = path.with_extension("partial");
        self.disk.create(&partial, bytes)?;
        self.disk.sync(&partial)?;
        self.disk.rename(&partial, path)?;
        if let Some(folder) = path.parent() {
            self.disk.sync_folder(folder)?;
        }
        Ok(())
    }

    /// The answer to session `thread`'s `recall` `message`: the copy, with the changes that wait on top, as the session
    /// would read it in its own folder. The host answers it whether or not an app is connected. A session the host
    /// can't find gets an error with no result, so it reads the copy itself, as before. A stale copy is repaired first
    /// ([`Self::repair`]). While the app's withdrawal has not taken effect, the answer is a refusal: the copy may
    /// still hold the notes the app took away.
    pub(crate) fn recall(&self, thread: &str, message: &Value) -> Value {
        let Some((agent, folder)) = (self.session)(thread) else {
            return json!({"jsonrpc": "2.0", "id": message["id"],
                          "error": {"code": -32602, "message": "this machine has no such session"}});
        };
        let session = tools::Session::on_copy(self.copy.clone(), &folder, agent, thread.to_string());
        let _held = self.hold();
        self.repair();
        if matches!(self.stale(), Some(Stale::Withdrawn { .. })) && self.copy.copy_mark().is_some() {
            return nexus_workbench::memory::recalled(message, Err(WITHDRAWING.to_string()));
        }
        nexus_workbench::memory::recalled(message, session.call("recall", &message["params"]["arguments"]))
    }

    /// Whether the note that tool `name`'s `arguments` name has a change waiting. The id is read as the app reads it
    /// (`tools::note_id`), so any form of the same UUID matches. An id that does not parse waits here too: the queue
    /// then refuses it, as the app would; so does a missing one. A `remember` names no note. A queue that does not read
    /// may hold one: the write waits here, and [`Self::keep`] refuses it.
    fn has_waiting(&self, name: &str, arguments: &Value) -> bool {
        if name == "remember" {
            return false;
        }
        let id = arguments["id"]
            .as_str()
            .and_then(|id| nexus_agent_memory::Uuid::parse_str(id).ok());
        let Some(id) = id else {
            return true;
        };
        self.queue
            .changes()
            .map_or(true, |changes| changes.iter().any(|change| change.note() == id))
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
        // The push reads the queue first too: one that does not read now is a sure refusal, before anything is kept.
        // It could also hold a change this one must wait behind.
        self.queue.changes().map_err(failed)?;
        // Checked against the copy as the app will have it once it took every waiting change: a stale copy is
        // repaired first, and one that stays stale keeps nothing.
        self.repair();
        if self.stale().is_some() {
            return Err(STALE_COPY.to_string());
        }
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
        // On disk before the push: a crash between the push and the copy below leaves it, and the next `recall`, retry
        // or write shows this change, and only it.
        if let Err(error) = self.mark(&Stale::Pending(vec![change.id])) {
            return Err(self.refused(failed(error)));
        }
        let id = change.id;
        let kept = change.clone();
        match self.queue.push(change) {
            Ok(()) => {}
            // Before the rename: the queue did not change. The copy was not stale before the mark.
            Err(PushError::Refused(error)) => {
                self.clear_stale();
                return Err(self.refused(error));
            }
            // After the rename, at the folder sync: the change waits all the same, if the queue shows it.
            Err(PushError::Unsynced(error)) => match self.queue.changes() {
                Ok(changes) if changes.iter().any(|change| change.id == id) => {
                    eprintln!("nexus-host: a kept change may not outlive a machine crash: {error}");
                }
                Ok(_) => {
                    self.clear_stale();
                    return Err(self.refused(error));
                }
                // Its record and the mark stay: a retry is told the same, and the change shows once the queue reads.
                Err(read) => {
                    eprintln!("nexus-host: a change's push did not sync ({error}) and the queue did not read: {read}");
                    return Err(UNKNOWN_RETRY.to_string());
                }
            },
        }
        // On disk from here: the change is kept, whatever the copy can show now. The copy shows every other one.
        match self.show(shown, std::slice::from_ref(&kept)) {
            Ok(()) => self.clear_stale(),
            Err(error) => eprintln!("nexus-host: the notes' copy shows a kept change at the next recall: {error}"),
        }
        Ok(answer)
    }

    /// `error`, for a change the queue refused: its record goes.
    fn refused(&self, error: String) -> String {
        if let Err(error) = self.prune() {
            eprintln!("nexus-host: a refused change's record stays until the next write: {error}");
        }
        error
    }

    /// Makes the copy `notes` with `changes` on top.
    fn show(&self, notes: CloudNotes, changes: &[QueuedChange]) -> std::io::Result<()> {
        self.copy.install_copy(&notes.with_queued(changes))
    }

    /// The app sent the fresh copy `notes`: the copy is it, with what still waits on top. It always takes effect, also
    /// when the queue does not read: an empty copy (sharing turned off) then still removes the app's notes, and the
    /// waiting changes show again at the next `recall` ([`Self::repair`]).
    pub(crate) fn install(&self, notes: CloudNotes) -> std::io::Result<()> {
        let _held = self.hold();
        // Read once: the generation and the rebinding below must agree about the mark.
        let stale = self.stale();
        // Each copy from the app gets a newer generation than any copy or withdrawal before it.
        let newest = self.newest_generation(stale.as_ref());
        // A withdrawal is marked before the copy changes: it is repaired from no notes at all, never from what the
        // machine showed before. It covers the copies up to `newest` only.
        let withdrawal = notes.notes.is_empty();
        // A withdrawal of every copy (an older host's mark, or one that does not read) is first bound to the copies so
        // far, so it never covers this one. A copy that cannot be published so is not published: the mark would
        // withdraw it at the next repair.
        let unbound = matches!(stale, Some(Stale::Withdrawn { upto: None }));
        if withdrawal || unbound {
            match self.mark(&Stale::Withdrawn { upto: Some(newest) }) {
                Err(error) if !withdrawal => return Err(error),
                Err(error) => eprintln!("nexus-host: the notes' copy has no stale mark: {error}"),
                Ok(()) => {}
            }
        }
        match self.queue.changes() {
            Ok(changes) => {
                self.copy
                    .install_copy_as(&notes.with_queued(&changes), newest + 1, false)?;
                self.clear_stale();
                Ok(())
            }
            Err(error) => {
                eprintln!("nexus-host: could not read the note changes that wait for the app: {error}");
                // The copy says it is the app's alone: a host that stops before the mark below repairs it all the
                // same ([`Self::stale`]).
                self.copy.install_copy_as(&notes, newest + 1, true)?;
                // Marked only once the copy is the app's alone: a repair puts the waiting changes on top of it, never
                // on top of a copy that already shows them (#2341).
                if !withdrawal && let Err(error) = self.mark(&Stale::All) {
                    eprintln!("nexus-host: the notes' copy has no stale mark: {error}");
                }
                Ok(())
            }
        }
    }

    /// When the copy may miss waiting changes (the mark, [`Stale`]): it gets them on top, then the mark goes. It adds
    /// agents' changes only, never a note the app took away. A failure leaves the mark for the next try, and a
    /// withdrawal still removes the app's notes while the queue does not read.
    fn repair(&self) {
        let Some(stale) = self.stale() else {
            return;
        };
        let changes = self.queue.changes();
        let repaired = match (stale, changes) {
            (Stale::Withdrawn { .. }, Ok(changes)) => self.show(CloudNotes::default(), &changes),
            (Stale::Withdrawn { .. }, Err(error)) => self.copy.remove_copy().and(Err(error)),
            (Stale::All, Ok(changes)) => self.copy.copied_notes().and_then(|notes| self.show(notes, &changes)),
            (Stale::Pending(ids), Ok(changes)) => {
                let pending: Vec<_> = changes.into_iter().filter(|change| ids.contains(&change.id)).collect();
                self.copy.copied_notes().and_then(|notes| self.show(notes, &pending))
            }
            (_, Err(error)) => Err(error),
        };
        match repaired {
            Ok(()) => self.clear_stale(),
            Err(error) => eprintln!("nexus-host: the notes' copy may miss waiting changes: {error}"),
        }
    }

    /// Why the copy may miss waiting changes, if it may: its stale mark, or a copy that is the app's alone
    /// ([`nexus_agent_memory::CopyMark::app_only`]), which then gets them all. A mark that does not read is taken as a
    /// withdrawal: the safe side. A withdrawal is not about a copy the app sent after it (#2353).
    fn stale(&self) -> Option<Stale> {
        let marked = match self.disk.read(&self.stale) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes).unwrap_or(Stale::WITHDRAWN)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => Some(Stale::WITHDRAWN),
        };
        let app_only = self.copy.copy_mark().is_some_and(|mark| mark.app_only);
        match marked {
            Some(Stale::Withdrawn { upto }) if self.withdrawn(upto) => Some(Stale::Withdrawn { upto }),
            // A copy of the app's alone misses every waiting change, whatever an older mark names.
            _ if app_only => Some(Stale::All),
            Some(Stale::Withdrawn { .. }) => None,
            marked => marked,
        }
    }

    /// Whether a withdrawal of the copies up to `upto` covers the copy as it is: no copy, one no newer, or a
    /// withdrawal of every copy.
    fn withdrawn(&self, upto: Option<u64>) -> bool {
        match (upto, self.copy.copy_mark()) {
            (None, _) | (_, None) => true,
            (Some(upto), Some(mark)) => mark.generation <= upto,
        }
    }

    /// The newest generation a copy or a withdrawal has had on this machine, with the copy's mark `stale`.
    fn newest_generation(&self, stale: Option<&Stale>) -> u64 {
        let copy = self.copy.copy_mark().map_or(0, |mark| mark.generation);
        match stale {
            Some(Stale::Withdrawn { upto: Some(upto) }) => copy.max(*upto),
            _ => copy,
        }
    }

    /// Marks the copy stale, on disk before this returns. It names changes by id only: no note text.
    fn mark(&self, stale: &Stale) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(stale).map_err(std::io::Error::other)?;
        self.write_synced(&self.stale, &bytes)
    }

    /// A mark a crash brings back only costs one more repair.
    fn clear_stale(&self) {
        if let Err(error) = self.disk.remove(&self.stale)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("nexus-host: the notes' copy stays marked stale: {error}");
        }
    }

    /// Removes the change the app is done with, if any, and answers the oldest one left that is the app's: one whose
    /// session `takes` says it takes. An app is never done with another app's change.
    fn next(
        &self,
        done: Option<nexus_agent_memory::Uuid>,
        takes: impl Fn(&str) -> bool,
    ) -> std::io::Result<Option<QueuedChange>> {
        let _held = self.hold();
        let done = done.filter(|done| {
            self.queue.changes().is_ok_and(|changes| {
                changes
                    .iter()
                    .any(|change| change.id == *done && takes(&change.session))
            })
        });
        if let Some(done) = done {
            self.queue.done(done)?;
            if let Err(error) = self.prune() {
                eprintln!("nexus-host: the record of a change the app took stays until the next write: {error}");
            }
        }
        Ok(self.queue.changes()?.into_iter().find(|change| takes(&change.session)))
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
    /// The app that asks, as its connection named it ([`crate::server`]). None: an app that named none.
    #[serde(default)]
    app: Option<String>,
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
        let apps = self.hub.session_apps.clone();
        let takes = move |session: &str| apps.takes(taken.app.as_deref(), session);
        let next = nexus_task::spawn_blocking(move || queue.next(taken.done, takes))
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
