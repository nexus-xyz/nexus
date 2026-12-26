//! The session list: which rows a filter takes, and what each `watchSessions` push holds.

use std::collections::BTreeMap;

use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::error::ErrorObject;
use serde_json::{Value, json};

use crate::{FakeServer, Follows, Watch, text};

/// The most rows in one `sessionsChanged` push.
const ROWS: usize = 100;

fn by_id(rows: &[Value]) -> BTreeMap<String, Value> {
    rows.iter().map(|row| (text(row, "id"), row.clone())).collect()
}

fn takes(filter: &WatchSessionsArgs, row: &Value) -> bool {
    let state = || filter.state.iter().any(|state| json!(state) == row["state"]);
    filter
        .project
        .as_ref()
        .is_none_or(|project| row["project"] == project.as_str())
        && (filter.state.is_empty() || state())
        && filter
            .archived
            .is_none_or(|archived| (row["archived"] == true) == archived)
}

impl FakeServer {
    pub(crate) fn rows(&self, filter: &WatchSessionsArgs) -> Vec<Value> {
        let shown = self.sessions.values().filter(|session| self.shows(session));
        let rows = shown.map(|session| {
            let mut row = session.row();
            if let Some(details) = session.row.get("details").filter(|_| filter.details) {
                row["details"] = details.clone();
            }
            row
        });
        rows.filter(|row| takes(filter, row) && self.is_within(filter, row))
            .collect()
    }

    /// Refuses a `within` that names no session here.
    pub(crate) fn has_within(&self, filter: &WatchSessionsArgs) -> Result<(), ErrorObject> {
        let top = filter.within.as_deref().map(|top| self.session(top));
        top.transpose().map(drop)
    }

    /// Whether the row is `within`'s session, or below it. A row names its parent, so this walks up.
    fn is_within(&self, filter: &WatchSessionsArgs, row: &Value) -> bool {
        let Some(top) = &filter.within else { return true };
        let mut at = Some(text(row, "id"));
        for _ in 0..=self.sessions.len() {
            let Some(id) = at else { return false };
            if id == *top {
                return true;
            }
            at = self
                .sessions
                .get(&id)
                .and_then(|session| session.row["parent"].as_str())
                .map(str::to_owned);
        }
        false
    }

    /// The first push of a watch on the account: all of it.
    pub(crate) fn start_account(&mut self, sub: u32) {
        let watch = Watch {
            session: String::new(),
            follows: Follows::Account,
            read: 0,
        };
        self.watches.insert(sub, watch);
        let payload = json!({
            "reset": true, "more": false, "orgs": self.orgs, "projects": self.projects, "removedOrgs": [],
            "removedProjects": [],
        });
        self.send_to(sub, "accountChanged", payload, None);
    }

    /// The first pushes of a list: every row, in pages. An empty list is one empty page.
    pub(crate) fn start_list(&mut self, sub: u32, filter: WatchSessionsArgs) {
        let rows = self.rows(&filter);
        let sent = by_id(&rows);
        let watch = Watch {
            session: String::new(),
            follows: Follows::Sessions { filter, sent },
            read: 0,
        };
        self.watches.insert(sub, watch);
        let pages = rows.len().div_ceil(ROWS).max(1);
        for page in 0..pages {
            let rows: Vec<&Value> = rows.iter().skip(page * ROWS).take(ROWS).collect();
            let payload = json!({"reset": page == 0, "more": page + 1 < pages, "rows": rows, "removed": []});
            if !self.send_to(sub, "sessionsChanged", payload, None) {
                return;
            }
        }
    }

    /// Sends each watch what changed since its last push: the messages that wait, what an agent asks for, and the list.
    pub(crate) fn send_news(&mut self) {
        self.send_queues();
        self.send_asks();
        self.send_lists();
        self.send_projects();
        self.send_pull_requests();
        self.send_terminals();
        self.send_schedules();
        self.send_notes();
        self.send_engine_update();
    }

    fn send_lists(&mut self) {
        let subs: Vec<u32> = self.watches.keys().copied().collect();
        for sub in subs {
            let Some(Follows::Sessions { filter, sent }) = self.watches.get(&sub).map(|watch| &watch.follows) else {
                continue;
            };
            let rows = self.rows(filter);
            let changed: Vec<Value> = rows
                .iter()
                .filter(|row| sent.get(&text(row, "id")) != Some(row))
                .cloned()
                .collect();
            let now = by_id(&rows);
            let removed: Vec<String> = sent.keys().filter(|id| !now.contains_key(*id)).cloned().collect();
            if changed.is_empty() && removed.is_empty() {
                continue;
            }
            if let Some(Follows::Sessions { sent, .. }) = self.watches.get_mut(&sub).map(|watch| &mut watch.follows) {
                *sent = now;
            }
            let payload = json!({"reset": false, "more": false, "rows": changed, "removed": removed});
            self.send_to(sub, "sessionsChanged", payload, None);
        }
    }
}
