//! Putting a session aside: snoozed until a time, or settled once its pull request merged
//! (`nexus_workbench::snooze`).

use serde::{Deserialize, Serialize};

use crate::event::ThreadSummary;

/// Where the session stands, aside from the active list. Every field is stored; an active session writes none of
/// them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Aside {
    /// Snoozed until this time (ms since the epoch). A time in the past is awake.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<i64>,
    /// When its pull request's merge settled it; None while it is in the active list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled_at: Option<i64>,
    /// The pull request whose merge settled it. Kept after the session comes back: that merge does not settle it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled_by: Option<u64>,
    /// The person opted out: a merge never settles it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_listed: bool,
    /// A subsession only: the head of its branch whose merge into its parent's branch archived it
    /// (`linked/merged.rs`). Kept after the person restores it: no merge archives it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_head: Option<String>,
}

impl ThreadSummary {
    /// Archived or settled: the session is put to rest. It runs nothing, and only the person's own message starts a
    /// turn in it. An agent or Nexus first brings it back with the app action `session.restore`. A snoozed session is
    /// not dormant: it still works.
    pub fn dormant(&self) -> bool {
        self.archived || self.aside.settled_at.is_some()
    }
}
