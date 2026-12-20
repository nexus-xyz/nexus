//! A cloud machine's project memory: which path each memory call of a session takes, and the call itself on the
//! synced path. One lock per project serializes pulls, reads and writes, so none sees another's half.
//!
//! The state route decides the path ([`route`]). Synced stays known: each pull would see a change. Today's path is
//! checked again after [`RECHECK`], so a project whose memory was turned on moves over. No answer is never taken for
//! today's path.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use nexus_client::project_memory::read_state;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::answers::{self, failed, unconfirmed};
use super::operations::{Operations, Stage};
use super::ports::{Cache, Gateway};
use super::route::{self, State};
use super::sync::{self, Failed};
use super::write::{self, Call, Wrote};

/// How long today's path, or a denial, stands before the state route is asked again.
const RECHECK: Duration = Duration::from_secs(60);
/// The bound on one memory call: under the 30 seconds a session waits for its relayed call.
const BOUND: Duration = Duration::from_secs(25);

/// What the host does with a session's memory call.
#[derive(Debug, PartialEq)]
pub(crate) enum Handled {
    /// The tool's answer.
    Answer(Value),
    /// Today's path: the notes' copy, the app and the machine's queue.
    Legacy,
}

struct Held {
    cache: Box<dyn Cache>,
    operations: Operations,
    known: Option<(State, Instant)>,
}

pub(crate) struct ProjectMemory {
    project: String,
    gateway: Box<dyn Gateway>,
    held: Mutex<Held>,
}

impl ProjectMemory {
    pub(crate) fn new(project: &str, gateway: Box<dyn Gateway>, cache: Box<dyn Cache>, operations: Operations) -> Self {
        Self {
            project: project.into(),
            gateway,
            held: Mutex::new(Held {
                cache,
                operations,
                known: None,
            }),
        }
    }

    /// The machine's project memory, in `dir/project-memory/`: the shared cache and the operation records.
    ///
    /// A file that does not open never sends the project's calls to today's path: the cache then refuses every use,
    /// so a synced project's calls answer "try again", and the records last only while the host runs.
    pub(crate) fn open(dir: &Path, project: &str, gateway: Box<dyn Gateway>) -> io::Result<Self> {
        use nexus_agent_memory::project::ProjectCache;
        let root = dir.join("project-memory");
        let cache: Box<dyn Cache> = match ProjectCache::open(&ProjectCache::path(&root, "machine", project)) {
            Ok(cache) => Box::new(cache),
            Err(error) => {
                eprintln!("project memory: {project}: the cache did not open: {error}");
                Box::new(Unavailable)
            }
        };
        let operations = Operations::open(&root.join("operations.sqlite")).or_else(|error| {
            eprintln!("project memory: {project}: the operation records did not open: {error}");
            Operations::in_memory()
        });
        let operations = operations.map_err(|error| io::Error::other(error.to_string()))?;
        Ok(Self::new(project, gateway, cache, operations))
    }

    /// A session's memory call `tool` with `arguments`, from session `thread`.
    pub(crate) async fn call(&self, thread: &str, tool: &str, arguments: &Value, now_secs: u64) -> Handled {
        if let Ok(handled) = tokio::time::timeout(BOUND, self.unbounded(thread, tool, arguments, now_secs)).await {
            return handled;
        }
        // Out of time. The lock went with the call, but another call may hold it now: never wait for it again.
        let answer = match self.held.try_lock() {
            Ok(held) => not_reached(&held.operations, &self.project, arguments),
            Err(_) => unsure(tool, &self.project, arguments),
        };
        Handled::Answer(answer)
    }

    async fn unbounded(&self, thread: &str, tool: &str, arguments: &Value, now_secs: u64) -> Handled {
        let mut held = self.held.lock().await;
        let held = &mut *held;
        let project = self.project.as_str();
        match self.state(held).await {
            State::Synced => {}
            legacy if legacy.legacy() => return recorded(&held.operations, project, thread, arguments),
            State::Denied => return Handled::Answer(failed(answers::DENIED, project, json!({}))),
            _ => return Handled::Answer(not_reached(&held.operations, project, arguments)),
        }
        if tool == "recall" {
            return match sync::pull(self.gateway.as_ref(), project, held.cache.as_mut(), &held.operations).await {
                Ok(generation) => {
                    let _ = held.operations.void_before(generation);
                    Handled::Answer(recall(held.cache.as_ref(), arguments, project, generation))
                }
                Err(Failed::Moved(moved)) => self.moved(held, moved, thread, arguments),
                Err(failure) => {
                    eprintln!("project memory: {project}: a pull failed: {}", why(&failure));
                    Handled::Answer(not_reached(&held.operations, project, arguments))
                }
            };
        }
        let call = Call {
            project,
            thread,
            tool,
            arguments,
            now_secs,
        };
        match write::write(self.gateway.as_ref(), held.cache.as_mut(), &held.operations, &call).await {
            Ok(Wrote::Answer(answer)) => {
                // A pull after it, so the next recall shows the change. The answer stands whatever this pull finds,
                // but a lost access or a purge it finds is applied now.
                if let Err(Failed::Moved(moved)) =
                    sync::pull(self.gateway.as_ref(), project, held.cache.as_mut(), &held.operations).await
                {
                    self.settle(held, moved);
                }
                Handled::Answer(answer)
            }
            Ok(Wrote::Moved(moved)) => self.moved(held, moved, thread, arguments),
            Err(failure) => {
                eprintln!("project memory: {project}: a write failed here: {}", why(&failure));
                Handled::Answer(not_reached(&held.operations, project, arguments))
            }
        }
    }

    /// A pull before the session's next call: at the host's start, on a wake and at a session's launch. It also
    /// drops the records too old to try again.
    pub(crate) async fn refresh(&self, now_secs: u64) {
        let mut held = self.held.lock().await;
        let held = &mut *held;
        let _ = held.operations.prune(now_secs);
        if self.state(held).await != State::Synced {
            return;
        }
        let project = self.project.as_str();
        match sync::pull(self.gateway.as_ref(), project, held.cache.as_mut(), &held.operations).await {
            Ok(generation) => {
                let _ = held.operations.void_before(generation);
            }
            Err(Failed::Moved(moved)) => {
                self.settle(held, moved);
            }
            Err(failure) => eprintln!("project memory: {project}: a pull failed: {}", why(&failure)),
        }
    }

    /// The project's state: the one known, or the state route's answer.
    async fn state(&self, held: &mut Held) -> State {
        if let Some((state, at)) = held.known
            && (state == State::Synced || at.elapsed() < RECHECK)
        {
            return state;
        }
        let state = match self.gateway.state(&self.project).await {
            Ok(reply) => match route::state(reply.status, reply.code()) {
                State::Synced => {
                    let memory = read_state(&reply.body);
                    // The parser fills what it cannot read with defaults: only Gateway's own words decide the path.
                    let enabled = reply.body["enabled"].as_bool();
                    let read = reply.body["access"]["read"].as_bool();
                    let readable = match enabled {
                        Some(true) => read.is_some() && reply.body["generation"].is_u64(),
                        Some(false) => true,
                        None => false,
                    };
                    if !readable {
                        eprintln!("project memory: {}: the state Gateway sent did not read", self.project);
                        State::Unknown
                    } else if enabled == Some(false) {
                        State::Off
                    } else if read == Some(false) {
                        State::Denied
                    } else {
                        // The cache learns the generation first (a purge since drops its notes), then shows nothing
                        // until it knows this machine may read.
                        let generation = u64::try_from(memory.generation).unwrap_or_default();
                        let _ = held.operations.void_before(generation);
                        let allowed = held
                            .cache
                            .observe_generation(generation)
                            .and_then(|()| held.cache.fence())
                            .and_then(|fence| held.cache.allow(fence, memory.access.write));
                        match allowed {
                            Ok(()) => State::Synced,
                            Err(error) => {
                                eprintln!(
                                    "project memory: {}: the cache did not take access: {error}",
                                    self.project
                                );
                                State::Unknown
                            }
                        }
                    }
                }
                other => other,
            },
            Err(_) => State::Unknown,
        };
        self.settle(held, state)
    }

    /// Takes `state` as known, and answers the state that stands. Off and Denied take the project's notes off the
    /// machine first; if that fails, the state stays unknown, so no call takes today's path and the next one purges
    /// again.
    fn settle(&self, held: &mut Held, state: State) -> State {
        let state = if state.purges() {
            // The records' text first: a crash in between leaves less text, never more.
            let purged = held
                .operations
                .purge_text()
                .map_err(|error| error.to_string())
                .and_then(|()| held.cache.purge_notes().map_err(|error| error.to_string()));
            match purged {
                Ok(()) => state,
                Err(error) => {
                    eprintln!(
                        "project memory: {}: the notes did not leave the machine: {error}",
                        self.project
                    );
                    State::Unknown
                }
            }
        } else {
            state
        };
        if held.known.map(|(known, _)| known) != Some(state) {
            eprintln!("project memory: {}: {state:?}", self.project);
        }
        held.known = (state != State::Unknown).then(|| (state, Instant::now()));
        state
    }

    fn moved(&self, held: &mut Held, moved: State, thread: &str, arguments: &Value) -> Handled {
        match self.settle(held, moved) {
            State::Absent | State::Off => recorded(&held.operations, &self.project, thread, arguments),
            State::Denied => Handled::Answer(failed(answers::DENIED, &self.project, json!({}))),
            State::Synced | State::Unknown => Handled::Answer(not_reached(&held.operations, &self.project, arguments)),
        }
    }
}

/// The cache when its file does not open: every use fails, so a synced project's calls answer "try again".
struct Unavailable;

impl Unavailable {
    fn error<T>() -> io::Result<T> {
        Err(io::Error::other("the project cache did not open"))
    }
}

impl Cache for Unavailable {
    fn fence(&self) -> io::Result<i64> {
        Self::error()
    }
    fn cursor(&self) -> io::Result<Option<String>> {
        Self::error()
    }
    fn notes(&self) -> io::Result<Vec<nexus_client::project_memory::Note>> {
        Self::error()
    }
    fn apply_snapshot_then_changes(
        &mut self,
        _: i64,
        _: &[nexus_client::project_memory::Note],
        _: &[nexus_client::project_memory::Change],
        _: &str,
    ) -> io::Result<()> {
        Self::error()
    }
    fn apply_changes(
        &mut self,
        _: i64,
        _: &str,
        _: &[nexus_client::project_memory::Change],
        _: &str,
    ) -> io::Result<()> {
        Self::error()
    }
    fn observe_generation(&mut self, _: u64) -> io::Result<()> {
        Self::error()
    }
    fn allow(&mut self, _: i64, _: bool) -> io::Result<()> {
        Self::error()
    }
    fn reset(&mut self) -> io::Result<()> {
        Self::error()
    }
    // Nothing is held: nothing is left to purge.
    fn purge_notes(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// `recall` on the cache as the pull left it.
fn recall(cache: &dyn Cache, arguments: &Value, project: &str, generation: u64) -> Value {
    match cache.notes() {
        Ok(notes) => match answers::recall(&notes, arguments, project, generation) {
            Ok(found) => answers::done(found, project),
            Err(message) => failed(&message, project, json!({})),
        },
        Err(error) => {
            eprintln!("project memory: {project}: the cache did not read: {error}");
            failed(answers::UNREACHABLE, project, json!({ "retryable": true }))
        }
    }
}

/// On today's path, a write this host already sent to Gateway is never sent there too: it answers from its record. A
/// record it cannot read sends nothing either way.
fn recorded(operations: &Operations, project: &str, thread: &str, arguments: &Value) -> Handled {
    let Some(operation) = arguments[nexus_workbench::memory::OPERATION_ID].as_str() else {
        return Handled::Legacy;
    };
    let record = match operations.get(operation) {
        Ok(Some(record)) => record,
        Ok(None) => return Handled::Legacy,
        Err(error) => {
            eprintln!("project memory: {project}: a record did not read: {error}");
            return Handled::Answer(failed(answers::NOT_RECORDED, project, json!({ "retryable": true })));
        }
    };
    if record.thread != thread {
        return Handled::Answer(failed(answers::NOT_THIS_SESSION, project, json!({})));
    }
    Handled::Answer(match (record.stage, record.answer) {
        (Stage::Confirmed | Stage::Refused, Some(answer)) => answer,
        (Stage::Void, _) => failed(answers::VOID, project, json!({})),
        _ => failed(answers::UNKNOWN_NOW, project, json!({})),
    })
}

/// No answer settled the call. A write already sent may have committed, so a retry with its `operationId` is safe;
/// anything else was not sent, and a new call is a new change.
fn not_reached(operations: &Operations, project: &str, arguments: &Value) -> Value {
    let pending = arguments[nexus_workbench::memory::OPERATION_ID]
        .as_str()
        .filter(|operation| {
            operations
                .get(operation)
                .ok()
                .flatten()
                .is_some_and(|record| record.stage == Stage::Pending)
        });
    match pending {
        Some(operation) => unconfirmed(operation, project),
        None => failed(answers::UNREACHABLE, project, json!({ "retryable": true })),
    }
}

/// Out of time while another call holds the project. A write with an `operationId` may have been sent; its retry with
/// the same ID is safe either way. Anything else was not.
fn unsure(tool: &str, project: &str, arguments: &Value) -> Value {
    match arguments[nexus_workbench::memory::OPERATION_ID].as_str() {
        Some(operation) if tool != "recall" => unconfirmed(operation, project),
        _ => failed(answers::UNREACHABLE, project, json!({ "retryable": true })),
    }
}

/// A failure's words for the log: never a note's text.
fn why(failure: &Failed) -> &str {
    match failure {
        Failed::Unanswered(why) | Failed::Local(why) => why,
        Failed::Moved(_) => "the project's state changed",
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
