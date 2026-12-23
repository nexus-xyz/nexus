//! What Gateway calls the other sessions of a cloud machine: the subsessions and the side chats inside the one session
//! that Gateway's own list shows.
//!
//! The app knows them by the machine's ids. A Gateway with `nestedSessions` lists the sessions within a session, each
//! with its own id and the machine's. The app asks when a window opens one whose name it does not know. A name never
//! changes, so nothing is watched. From then on such a session goes over the protocol as the first one does. Until
//! then, and on a Gateway without it, the relay is the way, as before.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use nexus_protocol::args::{ListSessionsArgs, WatchSessionsArgs};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::ListSessions;
use nexus_protocol::rows::SessionRow;
use nexus_protocol_client::Client;
use nexus_task::SpawnBoxed as _;

use super::core_calls::ask;
use super::{Machines, Server};

/// The waits before Gateway is asked again for a name it did not have: the machine tells it of a new session a moment
/// after it starts.
const FIRST_WAIT: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// How many pages of one answer are read. A page has up to 200 sessions.
const PAGES: usize = 10;

/// The names on one cloud machine.
#[derive(Default)]
pub(super) struct Names {
    /// Gateway's id of the session that they are within.
    within: String,
    /// Gateway's id of each session, by the machine's.
    known: HashMap<String, String>,
    asking: bool,
    wait: Duration,
    /// Not before this time again.
    next: Option<Instant>,
}

impl Names {
    /// Whether to ask now for a name that is not known. It counts as asked then.
    fn start(&mut self, within: &str, now: Instant) -> bool {
        if self.within != within {
            *self = Self {
                within: within.to_owned(),
                ..Self::default()
            };
        }
        let due = !self.asking && self.next.is_none_or(|next| next <= now);
        self.asking |= due;
        due
    }

    /// Takes the answer to the ask for `thread`. Whether it has a name that was not known.
    fn told(&mut self, thread: &str, names: HashMap<String, String>, now: Instant) -> bool {
        self.asking = false;
        let new = names
            .iter()
            .any(|(machine, name)| self.known.get(machine) != Some(name));
        self.known.extend(names);
        if self.known.contains_key(thread) {
            (self.wait, self.next) = (Duration::ZERO, None);
        } else {
            self.wait = (self.wait * 2).clamp(FIRST_WAIT, LONGEST_WAIT);
            self.next = Some(now + self.wait);
        }
        new
    }
}

impl Server {
    /// Gateway's id of session `thread` on this cloud machine. None: not known, or this is no cloud machine.
    pub(super) fn name_on_gateway(&self, thread: &str) -> Option<String> {
        let cloud = self.setting.cloud.as_ref()?;
        let first = cloud.session_id.as_ref()?;
        if cloud.thread_id.as_deref() == Some(thread) {
            return Some(first.clone());
        }
        let known = self.names.within == *first;
        self.names.known.get(thread).filter(|_| known).cloned()
    }
}

/// The sessions that `row` tells of, by the machine's ids: itself, and the chats beside it.
fn names_in(row: SessionRow) -> Vec<(String, String)> {
    let Some(details) = row.details else { return Vec::new() };
    let own = details.machine_session.map(|machine| (machine, row.id));
    let beside = details.side_chats.into_iter();
    let beside = beside.filter_map(|side| Some((side.machine_session?, side.id)));
    own.into_iter().chain(beside).collect()
}

/// Every session within `within`. What came before a page that failed counts too.
async fn list(client: &Client, within: &str) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let mut cursor = None;
    for _ in 0..PAGES {
        let args = ListSessionsArgs {
            filter: WatchSessionsArgs {
                within: Some(within.to_owned()),
                details: true,
                ..WatchSessionsArgs::default()
            },
            cursor: cursor.take(),
            limit: None,
        };
        let Ok(Ok(page)) = ask::<ListSessions>(client.clone(), args).await else {
            break;
        };
        names.extend(page.rows.into_iter().flat_map(names_in));
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    names
}

impl Machines {
    /// Asks Gateway for the name of session `thread` on cloud machine `machine`, when it offers names and none is known.
    pub(super) fn ask_name(&self, machine: &str, thread: &str) {
        let core = self.core.lock().ok().and_then(|core| core.clone());
        let Some(client) = core.and_then(|core| core()) else {
            return;
        };
        let offered = |hello: nexus_protocol::hello::ServerHello| hello.features.contains(&Feature::NestedSessions);
        if !client.hello().is_some_and(offered) {
            return;
        }
        let start = |server: &mut Server| {
            let within = server.setting.cloud.as_ref()?.session_id.clone()?;
            let ask = server.name_on_gateway(thread).is_none() && server.names.start(&within, Instant::now());
            ask.then_some(within)
        };
        let Some(within) = self.with_server(machine, start).flatten() else {
            return;
        };
        let (machines, machine, thread) = (self.me.clone(), machine.to_owned(), thread.to_owned());
        self.runtime.spawn_boxed(async move {
            let names = list(&client, &within).await;
            let Some(machines) = machines.upgrade() else { return };
            let told = |server: &mut Server| {
                server.names.within == within && server.names.told(&thread, names, Instant::now())
            };
            if machines.with_server(&machine, told) == Some(true) {
                // The windows read their sessions again, and those go over the protocol now.
                machines.changed(&machine);
            }
        });
    }
}

#[cfg(test)]
#[path = "core_names_tests.rs"]
mod tests;
