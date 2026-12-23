//! What the person chose about their sidebar, as this device keeps it. A pin, a snooze and a settle belong to the
//! session: its row has them (`SessionRow::listing`). This device's own ones count for a session on an older server,
//! and until they moved to their session ([`Arrangement::moves`]).

use std::collections::{BTreeMap, BTreeSet};

use nexus_protocol::rows::{SessionRow, SessionState};
use nexus_protocol::wire::Time;
use nexus_session_types::attention::Seen;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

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

/// A pin, a snooze or a settle that only this device keeps, for its session to keep. `updateSession` takes the fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub session: String,
    /// `None`: nothing to say, so leave it out. The same for the other fields.
    pub pinned: Option<bool>,
    pub settled: Option<bool>,
    pub snoozed_until: Option<Time>,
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
    /// Whether `row` is pinned: by its own row, or on this device.
    pub(super) fn pinned(&self, row: &SessionRow) -> bool {
        row.listing.as_ref().is_some_and(|listing| listing.pinned) || self.pinned_sessions.contains(&row.id)
    }

    /// Where `row` is put aside: as its own row says, else as this device does.
    pub(super) fn put_aside(&self, row: &SessionRow) -> PutAside {
        if let Some(aside) = own_aside(row) {
            return aside;
        }
        self.aside
            .get(&row.id)
            .map(|aside| aside.after(row))
            .unwrap_or_default()
    }

    /// What this device keeps for sessions whose server now keeps it, and that say nothing of their own. An app sends
    /// each with `updateSession`, then gives the answer's row to [`Arrangement::follow`]. A call that fails changes
    /// nothing: ask again when the list loads.
    pub fn moves(&self, rows: &[SessionRow], now: i64) -> Vec<Move> {
        let kept = |row: &&SessionRow| row.listing.is_some();
        let moves = rows.iter().filter(kept).map(|row| {
            let aside = match own_aside(row) {
                Some(_) => PutAside::default(),
                None => self.put_aside(row),
            };
            let own_pin = row.listing.as_ref().is_some_and(|listing| listing.pinned);
            Move {
                session: row.id.clone(),
                pinned: (!own_pin && self.pinned_sessions.contains(&row.id)).then_some(true),
                settled: aside.settled.then_some(true),
                snoozed_until: aside.snoozed_until.filter(|until| *until > now).and_then(wire_time),
            }
        });
        moves
            .filter(|one| one.pinned.is_some() || one.settled.is_some() || one.snoozed_until.is_some())
            .collect()
    }

    /// Forgets what this device kept for a session once the session's row says it, and that the person put a session
    /// aside once it came back by itself. An app calls it with the rows that changed, and saves the arrangement when it
    /// answers true. Without it, the session leaves the list again when its turn ends.
    ///
    /// An app that undoes a pin, a snooze or a settle also removes this device's own.
    pub fn follow(&mut self, rows: &[SessionRow]) -> bool {
        let mut changed = false;
        for row in rows {
            if row.listing.as_ref().is_some_and(|listing| listing.pinned) {
                changed |= self.pinned_sessions.remove(&row.id);
            }
            if own_aside(row).is_some() {
                changed |= self.aside.remove(&row.id).is_some();
                continue;
            }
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

/// Where `row` itself says it is put aside. None: it does not, or its server does not keep it.
fn own_aside(row: &SessionRow) -> Option<PutAside> {
    let listing = row.listing.as_ref()?;
    let aside = PutAside {
        snoozed_until: listing.snoozed_until.as_ref().map(super::millis),
        settled: listing.settled,
    };
    (aside != PutAside::default()).then_some(aside)
}

/// Milliseconds since 1970 as the wire writes a time.
fn wire_time(ms: i64) -> Option<Time> {
    let time = OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()?;
    time.format(&Rfc3339).ok().map(Time)
}

fn seen<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Seen, D::Error> {
    let mut seen = Seen::default();
    for (id, at) in BTreeMap::<String, i64>::deserialize(deserializer)? {
        seen.mark(&id, at);
    }
    Ok(seen)
}
