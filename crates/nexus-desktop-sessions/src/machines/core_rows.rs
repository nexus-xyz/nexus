//! When a cloud session starts, works or goes on another device, this app asks for its machines at once.
//!
//! The core protocol tells of each change of a session's row. The machines themselves come from Gateway's list, as
//! before ([`Cloud::refresh`](nexus_cloud::desktop::Cloud::refresh)), which the app also asks for every 30 seconds.
//! Without the protocol only that poll is left.

use std::collections::HashMap;
use std::sync::Weak;

use futures::{FutureExt as _, StreamExt as _};
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::rows::{SessionKind, SessionState};
use nexus_protocol::session::SessionsChanged;
use nexus_protocol_client::{Watch, WatchItem};
use nexus_task::SpawnBoxed as _;

use super::Machines;

/// What a row says of its machine.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    state: SessionState,
    archived: bool,
    /// A turn runs, so its machine is awake. A row does not say that a machine sleeps.
    busy: bool,
}

/// The code sessions as the server last said them.
#[derive(Default)]
struct Rows {
    known: HashMap<String, Seen>,
    /// A whole list comes in pages: what it says so far. The first one is no news: the app just asked for the machines.
    coming: Option<HashMap<String, Seen>>,
    listed: bool,
}

impl Rows {
    /// Takes one push. Whether a machine came, went, changed, or began to work.
    fn take(&mut self, push: SessionsChanged) -> bool {
        let code = push.rows.into_iter().filter(|row| row.kind == SessionKind::Code);
        let rows = code.map(|row| {
            let (state, archived, busy) = (row.state, row.archived, row.busy);
            (row.id, Seen { state, archived, busy })
        });
        if push.reset {
            self.coming = Some(HashMap::new());
        }
        if let Some(mut coming) = self.coming.take() {
            coming.extend(rows);
            if push.more {
                self.coming = Some(coming);
                return false;
            }
            let gone = self.known.keys().any(|id| !coming.contains_key(id));
            let news = gone || coming.iter().any(|(id, seen)| self.is_news(id, seen));
            self.known = coming;
            return std::mem::replace(&mut self.listed, true) && news;
        }
        let mut news = false;
        for (id, seen) in rows {
            news |= self.is_news(&id, &seen);
            self.known.insert(id, seen);
        }
        for id in push.removed {
            news |= self.known.remove(&id).is_some();
        }
        news
    }

    fn is_news(&self, id: &str, seen: &Seen) -> bool {
        self.known.get(id).is_none_or(|known| {
            known.state != seen.state || known.archived != seen.archived || (seen.busy && !known.busy)
        })
    }
}

impl Machines {
    /// Watches the rows with the sign-in in use, when nothing does yet.
    pub(super) fn watch_rows(&self) {
        let Ok(mut watching) = self.core_rows.lock() else {
            return;
        };
        if self.cloud_machines().is_none() || watching.as_ref().is_some_and(|task| !task.is_finished()) {
            return;
        }
        let core = self.core.lock().ok().and_then(|core| core.clone());
        let Some(client) = core.and_then(|core| core()) else {
            return;
        };
        let rows = client.watch_sessions(WatchSessionsArgs::default());
        let task = self.runtime.spawn_boxed(read(self.me.clone(), rows));
        *watching = Some(task.abort_handle());
    }
}

/// Reads until the connection closes for good, such as after a sign-out.
async fn read(machines: Weak<Machines>, mut watch: Watch<SessionsChanged>) {
    let mut rows = Rows::default();
    while let Some(item) = watch.next().await {
        let mut news = false;
        let mut next = Some(item);
        // One question for all that is here already.
        while let Some(item) = next.take() {
            if let WatchItem::Push(push) = item {
                news |= rows.take(push);
            }
            next = watch.next().now_or_never().flatten();
        }
        let Some(cloud) = machines.upgrade().and_then(|machines| machines.cloud_machines()) else {
            return;
        };
        if news {
            cloud.refresh().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn row(id: &str, kind: &str, state: &str, busy: bool) -> Value {
        json!({
            "id": id, "kind": kind, "title": "T", "state": state, "busy": busy, "openPrompts": 0, "queued": 0,
            "where": {"kind": "cloud", "machine": null}, "org": "org_1", "project": null, "agent": null, "model": null,
            "parent": null, "archived": false, "createdAt": "2026-12-22T06:30:00Z", "updatedAt": "2026-12-22T06:59:00Z",
        })
    }

    #[test]
    fn only_a_machine_that_came_went_or_began_to_work_is_news() {
        let mut rows = Rows::default();
        let mut take = |push: Value| rows.take(serde_json::from_value(push).expect("a push"));
        let code = |id: &str, busy: bool| row(id, "code", "running", busy);
        let whole = json!({"reset": true, "rows": [code("cs_1", false), row("chs_1", "chat", "running", false)]});
        assert!(!take(whole.clone()), "the first list");
        assert!(!take(whole), "the same list after a reconnect");
        assert!(
            !take(json!({"rows": [row("chs_1", "chat", "running", true)]})),
            "a chat"
        );
        assert!(take(json!({"rows": [code("cs_1", true)]})), "it works");
        assert!(!take(json!({"rows": [code("cs_1", true)]})), "only its title");
        assert!(!take(json!({"rows": [code("cs_1", false)]})), "its turn ended");
        assert!(
            take(json!({"rows": [row("cs_2", "code", "starting", false)]})),
            "a new one"
        );
        assert!(take(json!({"removed": ["cs_2"]})), "it went");
        assert!(!take(
            json!({"reset": true, "more": true, "rows": [code("cs_1", false)]})
        ));
        assert!(take(json!({"rows": [code("cs_3", false)]})), "one came while away");
    }
}
