//! A cloud session's `remember`, `edit` or `forget` in a synced project, sent to Gateway at once. The tool says a
//! change is saved only after Gateway committed it, and says it was not saved only when Gateway's answer proves that.
//! Any other outcome is unconfirmed: the agent may send the same arguments with the same `operationId`, and the host
//! then sends the same request again, so Gateway replays its first answer instead of applying it twice.
//!
//! The caller holds the project's lock and bounds the whole call.

use nexus_client::project_memory::{Refusal, Written, read_written, refusal};
use serde_json::{Value, json};

use super::answers::{self, failed, unconfirmed};
use super::operations::{Operations, Stage};
use super::ports::{Cache, Gateway, Sent};
use super::request::{self, Seen, WriteRequest};
use super::route::{self, State};
use super::sync::{self, Failed};

/// What a write came to.
#[derive(Debug, PartialEq)]
pub(crate) enum Wrote {
    /// The tool's answer.
    Answer(Value),
    /// The pull before it found the project's state changed: [`State::Denied`] (the caller purges and refuses), or
    /// [`State::Off`] or [`State::Absent`] (the caller answers from the write's record, or takes today's path when there
    /// is none: nothing was sent).
    Moved(State),
}

/// Who asks, and where.
pub(crate) struct Call<'a> {
    pub project: &'a str,
    pub thread: &'a str,
    pub tool: &'a str,
    pub arguments: &'a Value,
    pub now_secs: u64,
}

pub(crate) async fn write(
    gateway: &dyn Gateway,
    cache: &mut dyn Cache,
    operations: &Operations,
    call: &Call<'_>,
) -> Result<Wrote, Failed> {
    let project = call.project;
    let Some(operation) = call.arguments[nexus_workbench::memory::OPERATION_ID].as_str() else {
        return Ok(answer(failed(REFUSED_NO_ID, project, json!({}))));
    };
    if let Err(message) = request::fresh(operation, call.now_secs) {
        return Ok(answer(failed(&message, project, json!({}))));
    }
    if let Some(record) = operations.get(operation)? {
        if record.thread != call.thread {
            return Ok(answer(failed(answers::NOT_THIS_SESSION, project, json!({}))));
        }
        return match (record.stage, record.request, record.answer) {
            (Stage::Void, ..) => Ok(answer(failed(answers::VOID, project, json!({})))),
            (Stage::Confirmed | Stage::Refused, _, Some(stored)) => Ok(answer(stored)),
            (Stage::Pending, Some(request), _) => {
                // Learn the current generation first: a write made for an older one is never sent again.
                let generation = match pulled(gateway, project, cache, operations).await? {
                    Ok(generation) => generation,
                    Err(moved) => return Ok(moved.unwrap_or_else(|| answer(unconfirmed(operation, project)))),
                };
                if generation != record.generation {
                    return Ok(answer(failed(answers::VOID, project, json!({}))));
                }
                send(gateway, cache, operations, call, operation, &request, true).await
            }
            // Its text went with a delete or a purge.
            _ => Ok(answer(failed(answers::GONE, project, json!({})))),
        };
    }
    let generation = match pulled(gateway, project, cache, operations).await? {
        Ok(generation) => generation,
        // Nothing was recorded or sent: a new call is a new change.
        Err(moved) => {
            return Ok(
                moved.unwrap_or_else(|| answer(failed(answers::UNREACHABLE, project, json!({ "retryable": true }))))
            );
        }
    };
    let seen = seen(cache, call.arguments)?;
    let request = match request::derive(call.tool, call.arguments, project, generation, seen.as_ref()) {
        Ok(request) => request,
        Err(message) => return Ok(answer(failed(&message, project, json!({})))),
    };
    operations.begin(operation, call.thread, call.arguments, &request, call.now_secs)?;
    send(gateway, cache, operations, call, operation, &request, false).await
}

const REFUSED_NO_ID: &str = "This change has no operation id.";

fn answer(value: Value) -> Wrote {
    Wrote::Answer(value)
}

/// A pull before a write. `Ok(Err(Some(..)))`: the project moved; `Ok(Err(None))`: no answer. Every older record is
/// void after it.
async fn pulled(
    gateway: &dyn Gateway,
    project: &str,
    cache: &mut dyn Cache,
    operations: &Operations,
) -> Result<Result<u64, Option<Wrote>>, Failed> {
    match sync::pull(gateway, project, cache, operations).await {
        Ok(generation) => {
            operations.void_before(generation)?;
            Ok(Ok(generation))
        }
        // The caller decides from the record: a write sent before may have committed, so "off" proves nothing.
        Err(Failed::Moved(moved)) => Ok(Err(Some(Wrote::Moved(moved)))),
        Err(Failed::Unanswered(_)) => Ok(Err(None)),
        Err(local @ Failed::Local(_)) => Err(local),
    }
}

/// What the session read of the note an edit names.
fn seen(cache: &dyn Cache, arguments: &Value) -> Result<Option<Seen>, Failed> {
    let Some(id) = arguments["id"].as_str() else {
        return Ok(None);
    };
    Ok(cache.notes()?.into_iter().find(|note| note.id == id).map(|note| Seen {
        revision: u64::try_from(note.revision).unwrap_or_default(),
        title: note.title,
        tags: note.tags,
    }))
}

async fn send(
    gateway: &dyn Gateway,
    cache: &mut dyn Cache,
    operations: &Operations,
    call: &Call<'_>,
    operation: &str,
    request: &WriteRequest,
    retry: bool,
) -> Result<Wrote, Failed> {
    let project = call.project;
    let sent: Sent = gateway.write(request).await;
    let Ok(reply) = sent else {
        return Ok(answer(unconfirmed(operation, project)));
    };
    if reply.ok() {
        let saved = match read_written(&reply.body, reply.replayed) {
            Some(Written::Note(note)) => json!({ "message": answers::SAVED, "id": note.id, "revision": note.revision }),
            Some(Written::Deleted(tombstone)) => {
                json!({ "message": answers::DELETED, "id": tombstone.id, "revision": tombstone.revision })
            }
            Some(Written::Replayed(replay)) if replay.deleted => {
                json!({ "message": answers::DELETED, "id": replay.id, "revision": replay.revision })
            }
            Some(Written::Replayed(replay)) => {
                json!({ "message": answers::SAVED, "id": replay.id, "revision": replay.revision })
            }
            // Committed, but the answer does not say what: the note is in the next pull.
            None => json!({ "message": answers::SAVED, "id": request.note }),
        };
        return confirmed(gateway, cache, operations, operation, project, saved).await;
    }
    let settled = |message: &str| -> Result<Wrote, Failed> {
        let value = failed(message, project, json!({}));
        operations.settle(operation, Stage::Refused, &value)?;
        Ok(answer(value))
    };
    match route::state(reply.status, reply.code()) {
        State::Absent | State::Off => return settled(answers::OFF),
        State::Denied => return Ok(Wrote::Moved(State::Denied)),
        State::Synced | State::Unknown => {}
    }
    match refusal(reply.status, &reply.body) {
        // An earlier send of this create committed: the note's ID comes from the operation.
        Refusal::NoteExists {
            deleted: false,
            revision,
        } => {
            let saved = json!({ "message": answers::SAVED, "id": request.note, "revision": revision });
            confirmed(gateway, cache, operations, operation, project, saved).await
        }
        // A retry may meet its own earlier commit, deleted since: that settles nothing about this one.
        Refusal::NoteExists { deleted: true, .. } | Refusal::NoteDeleted { .. } | Refusal::NoteNotFound if retry => {
            settled(answers::GONE)
        }
        Refusal::NoteExists { .. } | Refusal::NoteDeleted { .. } | Refusal::NoteNotFound => settled(answers::NOTE_GONE),
        Refusal::VersionMismatch { .. } if retry => settled(answers::GONE),
        Refusal::VersionMismatch { .. } => settled(answers::CHANGED),
        Refusal::GenerationChanged { generation } => {
            // The project's notes were reset: this write and every older one are void, never sent again.
            let newer = generation
                .and_then(|generation| u64::try_from(generation).ok())
                .unwrap_or(request.generation + 1);
            let newer = newer.max(request.generation + 1);
            operations.void_before(newer)?;
            // The old generation's notes leave the cache now, even if the pull after it fails.
            cache.observe_generation(newer)?;
            let _ = sync::pull(gateway, project, cache, operations).await;
            Ok(answer(failed(answers::RESET, project, json!({}))))
        }
        Refusal::WriteForbidden => settled(answers::READ_ONLY),
        Refusal::Archived => settled(answers::ARCHIVED),
        Refusal::KeyReused => settled(answers::REFUSED),
        Refusal::Other if matches!(reply.status, 400 | 413 | 422) => settled(answers::REFUSED),
        // A failure of the server, the sign-in or the network path: it may have committed.
        _ => Ok(answer(unconfirmed(operation, project))),
    }
}

/// Gateway committed the write: record its answer, then pull so the next recall shows it. The answer stands even when
/// that pull fails.
async fn confirmed(
    gateway: &dyn Gateway,
    cache: &mut dyn Cache,
    operations: &Operations,
    operation: &str,
    project: &str,
    saved: Value,
) -> Result<Wrote, Failed> {
    let value = answers::done(saved, project);
    operations.settle(operation, Stage::Confirmed, &value)?;
    let _ = sync::pull(gateway, project, cache, operations).await;
    Ok(answer(value))
}

#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
