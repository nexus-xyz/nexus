//! What project memory needs from Gateway and from its local cache, in the contract's JSON. The host's adapters put the
//! shared memory client (`nexus_client`) and cache (`nexus_agent_memory`) behind them; tests use fakes.

use futures::future::BoxFuture;
use serde_json::Value;

use super::request::WriteRequest;

/// Gateway's answer to one call: its status, its error code (`error.code`) and its body.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Reply {
    pub status: u16,
    pub code: Option<String>,
    pub body: Value,
}

impl Reply {
    pub(crate) fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub(crate) fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
}

/// A call that got an answer, or why none came (the connection, a timeout). No answer settles nothing.
pub(crate) type Sent = Result<Reply, String>;

/// The project's memory routes, called with the machine's own token (`/v1/projects/{id}/memory...`).
pub(crate) trait Gateway: Send + Sync {
    /// `GET /v1/projects/{id}/memory`.
    fn state<'a>(&'a self, project: &'a str) -> BoxFuture<'a, Sent>;
    /// `GET .../snapshot?pageToken=`: `{ notes, cursor, nextPageToken, generation }`.
    fn snapshot<'a>(&'a self, project: &'a str, page: Option<&'a str>) -> BoxFuture<'a, Sent>;
    /// `GET .../changes?cursor=`: `{ changes, cursor, hasMore, generation }`.
    fn changes<'a>(&'a self, project: &'a str, cursor: &'a str) -> BoxFuture<'a, Sent>;
    /// One write, exactly as recorded: its method, path, `If-Match`, `Idempotency-Key`, `Nexus-Memory-Generation` and
    /// body.
    fn write<'a>(&'a self, request: &'a WriteRequest) -> BoxFuture<'a, Sent>;
}

/// The project's notes on this machine, as the last completed pull left them.
///
/// Every apply names the cache's fence, read when the pull began: a reset or purge since bumps it, and the apply then
/// fails as stale (`nexus_agent_memory::project::is_stale`) and changes nothing.
pub(crate) trait Cache: Send {
    /// The cache's fence.
    fn fence(&self) -> std::io::Result<i64>;
    /// The cursor of the last completed pull. None: no pull completed (or a reset or purge since).
    fn cursor(&self) -> std::io::Result<Option<String>>;
    /// The live notes, in the contract's `Note` shape.
    fn notes(&self) -> std::io::Result<Vec<Value>>;
    /// Replaces every note with `notes`, applies `changes` on top, and stores `cursor`, in one transaction.
    fn apply_snapshot_then_changes(
        &mut self,
        fence: i64,
        notes: &[Value],
        changes: &[Value],
        cursor: &str,
    ) -> std::io::Result<()>;
    /// Applies `changes` (`{ op, note | tombstone }`) and moves the cursor from `from` to `to`, in one transaction.
    /// Stale when the stored cursor is no longer `from`.
    fn apply_changes(&mut self, fence: i64, from: &str, changes: &[Value], to: &str) -> std::io::Result<()>;
    /// Gateway asked for a reset: drops every note and the cursor.
    fn reset(&mut self) -> std::io::Result<()>;
    /// Access is gone: drops every note and the cursor.
    fn purge_notes(&mut self) -> std::io::Result<()>;
}
