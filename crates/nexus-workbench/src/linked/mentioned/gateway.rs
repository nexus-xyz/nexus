//! A mentioned cloud session (`cs_…`) that this computer does not know: one the person started elsewhere, read while
//! the session mesh is off. Gateway answers its title, state, agent and repository (`GET /v1/sessions/{id}`), and its
//! machine's copy of its history gives its last exchanges. Each read runs under one deadline for the whole message. A
//! session Gateway does not answer in time keeps the title its link showed ([`mentions::missing_session`]).

use std::collections::HashMap;
use std::time::Duration;

use nexus_client::sessions::{Location, valid_id};
use tokio::time::{Instant, timeout_at};

use super::{ANOTHER_COMPUTER, Known, entry};
use crate::Workbench;
use crate::linked::cloud::{CloudSession, CloudSessions, history};
use crate::mentions::{self, Elsewhere, Place, Reach, SessionLink};

/// A cloud session as Gateway answered it, with its last exchanges when its history was read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Read {
    pub session: CloudSession,
    pub said: Option<Vec<(String, Option<String>)>>,
}

/// The entries of the sessions `links`, in the order typed: from this computer ([`entry`]), else from Gateway within
/// `deadline`, else what the link showed.
pub(crate) async fn entries(
    wb: Workbench,
    links: Vec<SessionLink>,
    caller: Option<String>,
    deadline: Duration,
) -> Vec<String> {
    let local = {
        let (wb, links) = (wb.clone(), links.clone());
        nexus_task::spawn_blocking(move || {
            let threads = wb.threads().unwrap_or_default();
            links
                .iter()
                .map(|link| entry(&wb, link, caller.as_deref(), &threads))
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default()
    };
    let unknown: Vec<&str> = links
        .iter()
        .zip(&local)
        .filter(|(_, known)| matches!(known, Known::Unknown(_)))
        .map(|(link, _)| link.id.as_str())
        .collect();
    let read = match wb.inner.host.cloud_sessions() {
        Some(sessions) if !unknown.is_empty() => read_all(sessions.as_ref(), &unknown, deadline).await,
        _ => HashMap::new(),
    };
    links
        .iter()
        .zip(local)
        .map(|(link, known)| render(link, known, &read))
        .collect()
}

/// A session's entry from what this computer knows, else from what Gateway answered, else from its link.
fn render(link: &SessionLink, known: Known, read: &HashMap<String, Read>) -> String {
    match (known, read.get(&link.id)) {
        (Known::Entry(entry), _) => entry,
        (Known::Unknown(reach), Some(read)) => cloud_entry(link, read, reach),
        (Known::Unknown(_), None) => mentions::missing_session(&link.id, link.title.as_deref()),
    }
}

/// Reads each cloud session of `ids` from Gateway, all at once, and leaves out one that fails or is not read by
/// `deadline`. An id that is not a cloud session's is not read.
pub(crate) async fn read_all(sessions: &dyn CloudSessions, ids: &[&str], deadline: Duration) -> HashMap<String, Read> {
    let until = Instant::now() + deadline;
    let reads = ids
        .iter()
        .filter(|id| valid_id(id))
        .map(|id| read_one(sessions, id.to_string(), until));
    futures::future::join_all(reads).await.into_iter().flatten().collect()
}

/// One session and, when it has a machine and a thread, its history. A history that fails or comes late leaves out
/// only the exchanges.
async fn read_one(sessions: &dyn CloudSessions, id: String, until: Instant) -> Option<(String, Read)> {
    let session = timeout_at(until, sessions.read(id.clone())).await.ok()?.ok()?;
    let page = match (session.machine_id(), &session.thread_id) {
        (Some(machine), Some(thread)) => timeout_at(until, sessions.history(machine.to_string(), thread.clone()))
            .await
            .ok()
            .and_then(Result::ok),
        _ => None,
    };
    let said = page.as_ref().and_then(history::exchanges);
    Some((id, Read { session, said }))
}

/// The entry of a session Gateway answered. A title Gateway lacks is the link's.
pub(crate) fn cloud_entry(link: &SessionLink, read: &Read, reach: Option<Reach>) -> String {
    let session = &read.session;
    let place = match session.location {
        Some(Location::Local) => Place::Computer(
            session
                .computer
                .as_ref()
                .map_or_else(|| ANOTHER_COMPUTER.into(), |computer| computer.id.clone()),
        ),
        _ => Place::Cloud,
    };
    let entry = Elsewhere {
        id: link.id.clone(),
        title: session.title.clone().or_else(|| link.title.clone()).unwrap_or_default(),
        agent: session.agent.clone(),
        status: Some(format!("{:?}", session.state).to_lowercase()),
        project: session.repo.clone(),
        place,
        said: read.said.clone(),
    };
    mentions::elsewhere_entry(&entry, reach)
}

#[cfg(test)]
#[path = "gateway_tests.rs"]
mod tests;
