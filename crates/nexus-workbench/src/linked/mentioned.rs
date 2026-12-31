//! A session that a message mentions, as the agent that gets the message sees it ([`crate::mentions`]): what the app
//! knows of it, where it runs, and whether that agent can message it. Reach comes from the checks a send makes
//! ([`Workbench::reach`], [`Workbench::cloud_child_reach`]), so the entry and a send cannot disagree. A cloud session
//! this computer does not know is read from Gateway ([`gateway`]).

use super::cloud::CloudChild;
use super::mesh::{self, DirectoryEntry};
use crate::Workbench;
use crate::event::ThreadSummary;
use crate::mentions::{self, Elsewhere, Place, Reach, SessionLink};

mod gateway;

pub(crate) use gateway::entries;

/// What `where` says for a session elsewhere whose computer the directory does not name.
const ANOTHER_COMPUTER: &str = "another computer";

/// What this computer alone knows of a mentioned session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Known {
    /// Its entry.
    Entry(String),
    /// Nothing, so Gateway may know it. The agent's reach to it, as an entry would say.
    Unknown(Option<Reach>),
}

/// What this computer knows of mentioned session `link`, from `threads` (this computer's store), its cloud children,
/// or the session mesh's directory as last read. `caller`: the session that gets the message. It is None before that
/// session exists, and then the entry says nothing of reach.
pub(crate) fn entry(wb: &Workbench, link: &SessionLink, caller: Option<&str>, threads: &[ThreadSummary]) -> Known {
    let id = link.id.as_str();
    if let Some(thread) = threads.iter().find(|thread| thread.id == id) {
        let Ok(events) = wb.events(id, 0) else {
            return Known::Entry(mentions::missing_session(id, link.title.as_deref()));
        };
        let reach = caller.map(|caller| reach_of(wb.reach(caller, id).is_ok(), None));
        return Known::Entry(mentions::session_entry(thread, &events, reach));
    }
    let child = wb
        .reader()
        .cloud_children()
        .ok()
        .and_then(|children| children.into_iter().find(|child| child.id == id));
    let listed = mesh::directory_entry(wb, id);
    let reach = caller.map(|caller| match &child {
        Some(_) => reach_of(wb.cloud_child_reach(caller, id).is_ok(), None),
        None => reach_of(
            wb.reach(caller, id).is_ok(),
            listed.as_ref().map(|entry| entry.reach.as_str()),
        ),
    });
    match elsewhere(id, child, listed) {
        Some(session) => Known::Entry(mentions::elsewhere_entry(&session, reach)),
        None => Known::Unknown(reach),
    }
}

/// A mentioned session's reach: none when a send's checks refuse it, else the directory's word for a session
/// elsewhere (`listed`), else direct.
fn reach_of(allowed: bool, listed: Option<&str>) -> Reach {
    match (allowed, listed) {
        (false, _) => Reach::Unreachable,
        (true, Some(listed)) => Reach::listed(listed),
        (true, None) => Reach::Direct,
    }
}

/// What the app knows of a session this computer's store does not hold: its cloud child row, if it started it, and
/// its directory entry. None when it knows neither.
fn elsewhere(id: &str, child: Option<CloudChild>, listed: Option<DirectoryEntry>) -> Option<Elsewhere> {
    let place = match (&child, &listed) {
        (Some(_), _) => Place::Cloud,
        (None, Some(entry)) if entry.kind == "cloud" => Place::Cloud,
        (None, Some(entry)) => Place::Computer(entry.computer_id.clone().unwrap_or_else(|| ANOTHER_COMPUTER.into())),
        (None, None) => return None,
    };
    let (status, project) = listed
        .as_ref()
        .map_or((None, None), |entry| (entry.status.clone(), entry.project_name.clone()));
    let title = child
        .as_ref()
        .map(|child| child.title.clone())
        .or_else(|| listed.as_ref().map(|entry| entry.title.clone()))
        .unwrap_or_default();
    Some(Elsewhere {
        id: id.to_string(),
        title,
        agent: child.as_ref().map(|child| child.agent.as_str().to_string()),
        status,
        project: project.or_else(|| child.and_then(|child| child.repo)),
        place,
        said: None,
    })
}

#[cfg(test)]
#[path = "mentioned_tests.rs"]
mod tests;
