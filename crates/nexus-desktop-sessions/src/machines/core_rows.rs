//! The rows of the person's cloud sessions, as the server tells them over the core protocol.
//!
//! The sidebar shows a session from its row until its machine is read ([`Machines::session_row`]), so a session whose
//! machine sleeps has its place, its settings and its state.
//!
//! When a cloud session starts, works or goes on another device, this app asks for its machines at once. The machines
//! themselves come from Gateway's list, as before
//! ([`Cloud::refresh`](nexus_cloud::desktop::Cloud::refresh)), which the app also asks for every 30 seconds: a row does
//! not say that a machine sleeps. Without the protocol only that poll is left.

use std::collections::HashMap;
use std::sync::Weak;

use futures::{FutureExt as _, StreamExt as _};
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::rows::{SessionKind, SessionRow, SessionState};
use nexus_protocol::session::SessionsChanged;
use nexus_protocol_client::{Status, Watch, WatchItem};
use nexus_task::SpawnBoxed as _;

use super::Machines;

/// The code sessions as the server last said them.
#[derive(Default)]
pub(super) struct Rows {
    known: HashMap<String, SessionRow>,
    /// A whole list comes in pages: what it says so far. The first one is no news: the app just asked for the machines.
    coming: Option<HashMap<String, SessionRow>>,
    listed: bool,
    /// Moves with each change that Gateway's own list of sessions shows too ([`Machines::rows_version`]).
    version: u64,
}

/// What a push changed.
#[derive(Debug, Default, PartialEq)]
struct Told {
    /// A machine came, went, changed, or began to work.
    machines: bool,
    /// The sessions whose rows changed.
    sessions: Vec<String>,
}

impl Rows {
    fn take(&mut self, push: SessionsChanged) -> Told {
        let code = push.rows.into_iter().filter(|row| row.kind == SessionKind::Code);
        let rows = code.map(|row| (row.id.clone(), row));
        if push.reset {
            self.coming = Some(HashMap::new());
        }
        if let Some(mut coming) = self.coming.take() {
            coming.extend(rows);
            if push.more {
                self.coming = Some(coming);
                return Told::default();
            }
            let gone: Vec<String> = self
                .known
                .keys()
                .filter(|id| !coming.contains_key(*id))
                .cloned()
                .collect();
            let mut told = self.told(coming.values());
            told.machines |= !gone.is_empty();
            self.version += u64::from(!gone.is_empty());
            told.sessions.extend(gone);
            self.known = coming;
            told.machines &= std::mem::replace(&mut self.listed, true);
            return told;
        }
        let rows: Vec<_> = rows.collect();
        let mut told = self.told(rows.iter().map(|(_, row)| row));
        self.known.extend(rows);
        for id in push.removed {
            if self.known.remove(&id).is_some() {
                told.machines = true;
                self.version += 1;
                told.sessions.push(id);
            }
        }
        told
    }

    /// What `rows` change. Moves the version when Gateway's own list changed with them.
    fn told<'a>(&mut self, rows: impl Iterator<Item = &'a SessionRow>) -> Told {
        let mut told = Told::default();
        let mut listed = false;
        for row in rows {
            let known = self.known.get(&row.id);
            if known == Some(row) {
                continue;
            }
            told.sessions.push(row.id.clone());
            let machine = known.is_none_or(|known| {
                known.state != row.state || known.archived != row.archived || (row.busy && !known.busy)
            });
            told.machines |= machine;
            listed |= machine
                || known.is_some_and(|known| {
                    (&known.agent, &known.model, &known.parent) != (&row.agent, &row.model, &row.parent)
                });
        }
        self.version += u64::from(listed);
        told
    }
}

impl Machines {
    /// The row of cloud session `session` (Gateway's id), as the server last told it.
    pub fn session_row(&self, session: &str) -> Option<SessionRow> {
        self.core_sessions.lock().ok()?.known.get(session).cloned()
    }

    /// Ends once the server's row of cloud session `session` (Gateway's id) says that it no longer starts. It never ends
    /// while no server tells its rows. It asks nothing: the rows come by themselves.
    pub(crate) fn session_runs(&self, session: &str) -> impl Future<Output = ()> + use<> {
        let mut changes = self.subscribe();
        let (machines, session) = (self.me.clone(), session.to_owned());
        async move {
            loop {
                let row = machines.upgrade().and_then(|machines| machines.session_row(&session));
                if row.is_some_and(|row| row.state != SessionState::Starting) {
                    return;
                }
                if changes.next().await.is_none() {
                    std::future::pending::<()>().await;
                }
            }
        }
    }

    /// For the app's tests: the server told this row.
    #[cfg(any(test, feature = "test-support"))]
    pub fn tell_row(&self, row: SessionRow) {
        if let Ok(mut rows) = self.core_sessions.lock() {
            rows.known.insert(row.id.clone(), row);
        }
    }

    /// Moves when Gateway's list of sessions (`GET /v1/sessions`) has something new. None: nobody tells it now.
    pub fn rows_version(&self) -> Option<u64> {
        let client = (self.core.lock().ok()?.clone()?)()?;
        let rows = self.core_sessions.lock().ok()?;
        (rows.listed && client.status() == Status::Up).then_some(rows.version)
    }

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
    if let Some(machines) = machines.upgrade() {
        machines.forget_rows();
    }
    while let Some(item) = watch.next().await {
        let Some(live) = machines.upgrade() else { return };
        let mut news = false;
        let mut next = Some(item);
        // One question for all that is here already.
        while let Some(item) = next.take() {
            if let WatchItem::Push(push) = item {
                news |= live.rows_told(push);
            }
            next = watch.next().now_or_never().flatten();
        }
        let cloud = live.cloud_machines();
        drop(live);
        let Some(cloud) = cloud else { return };
        if news {
            cloud.refresh().await;
        }
    }
    // Another person can sign in next.
    if let Some(machines) = machines.upgrade() {
        machines.forget_rows();
    }
}

impl Machines {
    fn forget_rows(&self) {
        if let Ok(mut rows) = self.core_sessions.lock() {
            *rows = Rows::default();
        }
    }

    /// Takes one push, and has the windows draw the sessions it changed. Whether the machines have to be read again.
    fn rows_told(&self, push: SessionsChanged) -> bool {
        let Ok(mut rows) = self.core_sessions.lock() else {
            return false;
        };
        let told = rows.take(push);
        drop(rows);
        let machines: Vec<String> = self.state.lock().map_or_else(
            |_| Vec::new(),
            |state| {
                let of = |server: &super::Server| {
                    let session = server.setting.cloud.as_ref()?.session_id.as_ref()?;
                    told.sessions.contains(session).then(|| server.setting.id.clone())
                };
                state.servers.iter().filter_map(of).collect()
            },
        );
        for machine in machines {
            self.changed(&machine);
        }
        told.machines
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
        let mut take = |push: Value| rows.take(serde_json::from_value(push).expect("a push")).machines;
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
    #[test]
    fn a_change_of_a_row_is_told_once_and_moves_the_version_when_the_list_shows_it() {
        let mut rows = Rows::default();
        let take = |rows: &mut Rows, push: Value| rows.take(serde_json::from_value(push).expect("a push"));
        let mut one = row("cs_1", "code", "running", false);
        take(&mut rows, json!({"reset": true, "rows": [one.clone()]}));
        let first = rows.version;
        assert_eq!(take(&mut rows, json!({"rows": [one.clone()]})), Told::default());

        one["listing"] = json!({"pinned": true, "settled": false});
        let told = take(&mut rows, json!({"rows": [one.clone()]}));
        assert_eq!((told.machines, told.sessions), (false, vec!["cs_1".to_owned()]));
        assert_eq!(rows.version, first, "Gateway's own list has no pin");
        assert!(
            rows.known["cs_1"]
                .listing
                .as_ref()
                .is_some_and(|listing| listing.pinned)
        );

        one["model"] = json!("opus");
        take(&mut rows, json!({"rows": [one]}));
        assert!(rows.version > first);
        let gone = take(&mut rows, json!({"reset": true, "rows": []}));
        assert_eq!((gone.machines, gone.sessions), (true, vec!["cs_1".to_owned()]));
    }
}
