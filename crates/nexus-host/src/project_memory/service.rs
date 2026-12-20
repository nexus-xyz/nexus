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
    pub(crate) fn open(dir: &Path, project: &str, gateway: Box<dyn Gateway>) -> io::Result<Self> {
        use nexus_agent_memory::project::ProjectCache;
        let root = dir.join("project-memory");
        let cache = ProjectCache::open(&ProjectCache::path(&root, "machine", project))?;
        let operations =
            Operations::open(&root.join("operations.sqlite")).map_err(|error| io::Error::other(error.to_string()))?;
        Ok(Self::new(project, gateway, Box::new(cache), operations))
    }

    /// A session's memory call `tool` with `arguments`, from session `thread`.
    pub(crate) async fn call(&self, thread: &str, tool: &str, arguments: &Value, now_secs: u64) -> Handled {
        if let Ok(handled) = tokio::time::timeout(BOUND, self.unbounded(thread, tool, arguments, now_secs)).await {
            return handled;
        }
        // Out of time. The lock went with the call: say what a retry would find.
        let held = self.held.lock().await;
        Handled::Answer(not_reached(&held.operations, &self.project, arguments))
    }

    async fn unbounded(&self, thread: &str, tool: &str, arguments: &Value, now_secs: u64) -> Handled {
        let mut held = self.held.lock().await;
        let held = &mut *held;
        let project = self.project.as_str();
        match self.state(held).await {
            State::Synced => {}
            legacy if legacy.legacy() => return recorded(&held.operations, project, arguments),
            State::Denied => return Handled::Answer(failed(answers::DENIED, project, json!({}))),
            _ => return Handled::Answer(not_reached(&held.operations, project, arguments)),
        }
        if tool == "recall" {
            return match sync::pull(self.gateway.as_ref(), project, held.cache.as_mut(), &held.operations).await {
                Ok(generation) => {
                    let _ = held.operations.void_before(generation);
                    Handled::Answer(recall(held.cache.as_ref(), arguments, project))
                }
                Err(Failed::Moved(moved)) => self.moved(held, moved, arguments),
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
            Ok(Wrote::Answer(answer)) => Handled::Answer(answer),
            Ok(Wrote::Moved(moved)) => self.moved(held, moved, arguments),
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
                    if !memory.enabled {
                        State::Off
                    } else if !memory.access.read {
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
        self.settle(held, state);
        state
    }

    /// Takes `state` as known. Off and Denied take the project's notes off the machine first.
    fn settle(&self, held: &mut Held, state: State) {
        if state.purges() {
            // The records' text first: a crash in between leaves less text, never more.
            let _ = held.operations.purge_text();
            let _ = held.cache.purge_notes();
        }
        if held.known.map(|(known, _)| known) != Some(state) {
            eprintln!("project memory: {}: {state:?}", self.project);
        }
        held.known = (state != State::Unknown).then(|| (state, Instant::now()));
    }

    fn moved(&self, held: &mut Held, moved: State, arguments: &Value) -> Handled {
        self.settle(held, moved);
        match moved {
            State::Absent | State::Off => recorded(&held.operations, &self.project, arguments),
            State::Denied => Handled::Answer(failed(answers::DENIED, &self.project, json!({}))),
            State::Synced | State::Unknown => Handled::Answer(not_reached(&held.operations, &self.project, arguments)),
        }
    }
}

/// `recall` on the cache as the pull left it.
fn recall(cache: &dyn Cache, arguments: &Value, project: &str) -> Value {
    match cache.notes() {
        Ok(notes) => match answers::recall(&notes, arguments, project) {
            Ok(found) => answers::done(found, project),
            Err(message) => failed(&message, project, json!({})),
        },
        Err(error) => {
            eprintln!("project memory: {project}: the cache did not read: {error}");
            failed(answers::UNREACHABLE, project, json!({ "retryable": true }))
        }
    }
}

/// On today's path, a write this host already sent to Gateway is never sent there too: it answers from its record.
fn recorded(operations: &Operations, project: &str, arguments: &Value) -> Handled {
    let record = arguments[nexus_workbench::memory::OPERATION_ID]
        .as_str()
        .and_then(|operation| operations.get(operation).ok().flatten());
    let Some(record) = record else {
        return Handled::Legacy;
    };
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
