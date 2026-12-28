//! The list of a session's terminals as it changes, which the fake looks at after every step.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::{FakeServer, Follows, Watch, text};

/// The rows by id, with no `head`: output alone is no change of the list.
fn by_id(rows: &[Value]) -> BTreeMap<String, Value> {
    let rows = rows.iter().map(|row| {
        let mut kept = row.clone();
        kept["head"] = Value::Null;
        (text(row, "id"), kept)
    });
    rows.collect()
}

impl FakeServer {
    fn first_page(&self, session: &str) -> Vec<Value> {
        let page = self.terminal_page(session, None, None).unwrap_or_default();
        page["terminals"].as_array().cloned().unwrap_or_default()
    }

    pub(crate) fn start_terminals(&mut self, sub: u32, session: String) {
        let rows = self.first_page(&session);
        let payload = json!({"session": session, "reset": true, "more": false, "terminals": rows, "removed": []});
        let watch = Watch {
            session,
            follows: Follows::Terminals { sent: by_id(&rows) },
            read: 0,
        };
        self.watches.insert(sub, watch);
        self.send_to(sub, "terminalsChanged", payload, None);
    }

    pub(crate) fn send_terminals(&mut self) {
        let subs: Vec<u32> = self.watches.keys().copied().collect();
        for sub in subs {
            let Some(watch) = self.watches.get(&sub) else { continue };
            let Follows::Terminals { sent } = &watch.follows else {
                continue;
            };
            let session = watch.session.clone();
            let rows = self.first_page(&session);
            let now = by_id(&rows);
            let is_new = |row: &&Value| {
                let id = text(row, "id");
                sent.get(&id) != now.get(&id)
            };
            let changed: Vec<Value> = rows.iter().filter(is_new).cloned().collect();
            let removed: Vec<String> = sent.keys().filter(|id| !now.contains_key(*id)).cloned().collect();
            if changed.is_empty() && removed.is_empty() {
                continue;
            }
            if let Some(Follows::Terminals { sent }) = self.watches.get_mut(&sub).map(|watch| &mut watch.follows) {
                *sent = now;
            }
            let payload = json!({
                "session": session, "reset": false, "more": false, "terminals": changed, "removed": removed,
            });
            self.send_to(sub, "terminalsChanged", payload, None);
        }
    }
}
