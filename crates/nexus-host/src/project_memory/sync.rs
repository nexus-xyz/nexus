//! One pull of the project's notes into the machine's cache: the changes after the stored cursor, or a whole snapshot
//! when there is none or Gateway asks for a reset. The caller holds the project's lock, so a pull and a read never see
//! each other's half.
//!
//! A snapshot's pages and the changes after it are staged in memory and published in one cache transaction. Before any
//! publish, the operation records lose the text of every note the pull removes (D67), so deleted text leaves this
//! machine even if the host stops in between.

use std::collections::BTreeSet;

use serde_json::Value;

use super::operations::Operations;
use super::ports::{Cache, Gateway, Reply};
use super::route::{self, State};

/// The most pages one pull reads before it gives up: a guard against a server that never says it is done.
const MOST_PAGES: usize = 1_000;

/// Why a pull did not complete.
#[derive(Debug, PartialEq)]
pub(crate) enum Failed {
    /// No answer, or one that settles nothing: try again later.
    Unanswered(String),
    /// Gateway's answer changed the project's state: [`State::Denied`], [`State::Off`] or [`State::Absent`].
    Moved(State),
    /// The machine's own cache or records failed.
    Local(String),
}

impl From<std::io::Error> for Failed {
    fn from(error: std::io::Error) -> Self {
        Self::Local(error.to_string())
    }
}

impl From<rusqlite::Error> for Failed {
    fn from(error: rusqlite::Error) -> Self {
        Self::Local(error.to_string())
    }
}

/// The body of a successful answer; anything else as a [`Failed`], or `Ok(None)` for a reset.
fn body(sent: super::ports::Sent) -> Result<Option<Value>, Failed> {
    let reply: Reply = sent.map_err(Failed::Unanswered)?;
    if reply.ok() {
        return Ok(Some(reply.body));
    }
    if reply.status == 410 && reply.code() == Some("memory_reset_required") {
        return Ok(None);
    }
    if let Some(denied) = route::denied(reply.status, reply.code()) {
        return Err(Failed::Moved(denied));
    }
    match route::state(reply.status, reply.code()) {
        moved @ (State::Off | State::Absent) => Err(Failed::Moved(moved)),
        _ => Err(Failed::Unanswered(format!("Gateway answered {}", reply.status))),
    }
}

/// Pulls the project's notes into `cache`. Answers the memory generation Gateway reported, if any.
pub(crate) async fn pull(
    gateway: &dyn Gateway,
    project: &str,
    cache: &mut dyn Cache,
    operations: &Operations,
) -> Result<Option<u64>, Failed> {
    let fence = cache.fence()?;
    if let Some(cursor) = cache.cursor()? {
        let Some(caught_up) = changes_after(gateway, project, &cursor).await? else {
            // A reset: the held notes may be ones Gateway purged, so they go now, before the snapshot is read.
            cache.reset()?;
            return snapshot(gateway, project, cache, operations).await;
        };
        operations.forget_notes(caught_up.deleted().iter().map(String::as_str))?;
        cache.apply_changes(fence, &cursor, &caught_up.changes, &caught_up.cursor)?;
        return Ok(caught_up.generation);
    }
    snapshot(gateway, project, cache, operations).await
}

/// The changes after a cursor, read until Gateway says there are no more.
struct CaughtUp {
    changes: Vec<Value>,
    cursor: String,
    generation: Option<u64>,
}

impl CaughtUp {
    fn deleted(&self) -> Vec<String> {
        self.changes
            .iter()
            .filter(|change| change["op"] == "delete")
            .filter_map(|change| change["tombstone"]["id"].as_str().map(String::from))
            .collect()
    }
}

/// None: Gateway asks for a fresh snapshot.
async fn changes_after(gateway: &dyn Gateway, project: &str, cursor: &str) -> Result<Option<CaughtUp>, Failed> {
    let mut caught_up = CaughtUp {
        changes: Vec::new(),
        cursor: cursor.to_string(),
        generation: None,
    };
    for _ in 0..MOST_PAGES {
        let Some(page) = body(gateway.changes(project, &caught_up.cursor).await)? else {
            return Ok(None);
        };
        let next = page["cursor"]
            .as_str()
            .ok_or_else(|| Failed::Unanswered("no cursor".into()))?;
        caught_up.cursor = next.to_string();
        caught_up.generation = generation(&page).or(caught_up.generation);
        caught_up
            .changes
            .extend(page["changes"].as_array().into_iter().flatten().cloned());
        if page["hasMore"] != true {
            return Ok(Some(caught_up));
        }
    }
    Err(Failed::Unanswered("the changes did not end".into()))
}

async fn snapshot(
    gateway: &dyn Gateway,
    project: &str,
    cache: &mut dyn Cache,
    operations: &Operations,
) -> Result<Option<u64>, Failed> {
    let fence = cache.fence()?;
    let (mut notes, mut cursor, mut seen_generation, mut page) = (Vec::new(), None::<String>, None, None::<String>);
    let mut done = false;
    for _ in 0..MOST_PAGES {
        let Some(answer) = body(gateway.snapshot(project, page.as_deref()).await)? else {
            // A page token too old: the next pull starts over.
            return Err(Failed::Unanswered("the snapshot expired while it was read".into()));
        };
        // Every page names the same cursor: the view the first page read.
        cursor = cursor.or_else(|| answer["cursor"].as_str().map(String::from));
        seen_generation = generation(&answer).or(seen_generation);
        notes.extend(answer["notes"].as_array().into_iter().flatten().cloned());
        page = answer["nextPageToken"].as_str().map(String::from);
        if page.is_none() {
            done = true;
            break;
        }
    }
    let cursor = cursor
        .filter(|_| done)
        .ok_or_else(|| Failed::Unanswered("the snapshot did not end".into()))?;
    // Then the changes since that view, before anything is shown.
    let caught_up = changes_after(gateway, project, &cursor)
        .await?
        .ok_or_else(|| Failed::Unanswered("the snapshot was reset while it was read".into()))?;
    let deleted: BTreeSet<String> = caught_up.deleted().into_iter().collect();
    let mut live: BTreeSet<String> = notes
        .iter()
        .filter_map(|note| note["id"].as_str().map(String::from))
        .collect();
    for change in &caught_up.changes {
        if change["op"] == "upsert"
            && let Some(id) = change["note"]["id"].as_str()
        {
            live.insert(id.to_string());
        }
    }
    live.retain(|id| !deleted.contains(id));
    operations.keep_only(live.iter().map(String::as_str))?;
    cache.apply_snapshot_then_changes(fence, &notes, &caught_up.changes, &caught_up.cursor)?;
    Ok(caught_up.generation.or(seen_generation))
}

fn generation(body: &Value) -> Option<u64> {
    body["generation"].as_u64()
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
