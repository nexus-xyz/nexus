//! What the person chose about their sidebar. The server's rows hold facts only, so the app keeps this.

use std::collections::{BTreeMap, BTreeSet};

use nexus_protocol::rows::{SessionRow, SessionState};
use nexus_session_types::attention::Seen;
use serde::{Deserialize, Serialize};

/// The section for the sessions in no project. The person can rename and move it, not delete it.
pub const DEFAULT_SECTION: &str = "default";
pub const DEFAULT_SECTION_NAME: &str = "General";

/// A section the person made: it holds sessions from any project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    pub name: String,
}

/// Where the person put a session aside. Both empty: in its place in the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PutAside {
    /// Snoozed until this time (ms since 1970). A time in the past is awake.
    pub snoozed_until: Option<i64>,
    pub settled: bool,
}

impl PutAside {
    /// What is left of it now that its session is as `row` says: a prompt wakes a snoozed session, and a new turn
    /// brings a settled one back.
    pub(super) fn after(&self, row: &SessionRow) -> PutAside {
        let works = row.busy || row.state == SessionState::Starting || row.open_prompts > 0;
        PutAside {
            snoozed_until: self.snoozed_until.filter(|_| row.open_prompts == 0),
            settled: self.settled && !works,
        }
    }
}

/// The person's sections, order, pins, folds and marks as read. A group's key is `gw:<project id>` or
/// `section:<section id>`, as Desktop saves them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Arrangement {
    /// The sections, top first.
    pub sections: Vec<Section>,
    /// The section each filed session is in, by session.
    pub in_section: BTreeMap<String, String>,
    /// Sections and projects in one order, by key. Empty: sections first, then projects.
    pub group_order: Vec<String>,
    /// Each group's dragged order of sessions, by the group's key.
    pub session_order: BTreeMap<String, Vec<String>>,
    pub pinned_sessions: BTreeSet<String>,
    /// By project id.
    pub pinned_projects: BTreeSet<String>,
    /// Folded groups, by key.
    pub folded: BTreeSet<String>,
    /// Groups that show every row, by key.
    pub show_all: BTreeSet<String>,
    /// Sessions whose subsessions are folded.
    pub folded_sessions: BTreeSet<String>,
    /// Subsessions the person moved to the top level. Only the row moves.
    pub detached: BTreeSet<String>,
    pub aside: BTreeMap<String, PutAside>,
    /// When the person last saw each session (ms since 1970).
    #[serde(deserialize_with = "seen")]
    pub seen: Seen,
}

impl Arrangement {
    /// Forgets that the person put a session aside once it came back by itself. An app calls it with the rows that
    /// changed, and saves the arrangement when it answers true. Without it, the session leaves the list again when its
    /// turn ends.
    pub fn bring_back(&mut self, rows: &[SessionRow]) -> bool {
        let mut changed = false;
        for row in rows {
            let Some(aside) = self.aside.get_mut(&row.id) else {
                continue;
            };
            let after = aside.after(row);
            changed |= *aside != after;
            *aside = after;
            if *aside == PutAside::default() {
                self.aside.remove(&row.id);
            }
        }
        changed
    }
}

fn seen<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Seen, D::Error> {
    let mut seen = Seen::default();
    for (id, at) in BTreeMap::<String, i64>::deserialize(deserializer)? {
        seen.mark(&id, at);
    }
    Ok(seen)
}
