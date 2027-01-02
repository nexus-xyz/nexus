//! `listSessionDirectory`: the person's sessions elsewhere, for an app, from the directory as the mesh's loop last
//! read it ([`super`]). Only the directory's own metadata: no message and no transcript.

use std::collections::HashSet;

use nexus_protocol::session_directory::{
    DirectoryReach, DirectorySession, DirectorySessionKind, DirectoryUnavailable, SessionDirectory,
};

use super::DirectoryEntry;
use crate::Workbench;

/// The directory for the app: every session elsewhere that has not ended, or why there is no directory.
pub async fn session_directory(wb: &Workbench) -> SessionDirectory {
    if wb.inner.host.bots_gateway().is_none() {
        return unavailable(DirectoryUnavailable::SignedOut);
    }
    if super::mesh_gateway(wb).await.is_none() {
        return unavailable(DirectoryUnavailable::MeshOff);
    }
    let here: HashSet<String> = wb
        .threads()
        .map(|threads| threads.into_iter().map(|thread| thread.id).collect())
        .unwrap_or_default();
    let directory = super::mesh(wb).directory.clone();
    SessionDirectory {
        sessions: listed(&directory, &here),
        unavailable: None,
    }
}

fn unavailable(why: DirectoryUnavailable) -> SessionDirectory {
    SessionDirectory {
        sessions: Vec::new(),
        unavailable: Some(why),
    }
}

/// The directory's entries as the app reads them, without this computer's own sessions (`here`) and the ended ones.
fn listed(directory: &[DirectoryEntry], here: &HashSet<String>) -> Vec<DirectorySession> {
    directory
        .iter()
        .filter(|entry| !here.contains(&entry.id) && entry.reach != "ended")
        .map(|entry| DirectorySession {
            id: entry.id.clone(),
            // Gateway writes `bot_run`; the protocol's values are camelCase.
            kind: match entry.kind.as_str() {
                "bot_run" => DirectorySessionKind::BotRun,
                kind => DirectorySessionKind::from(kind),
            },
            title: entry.title.clone(),
            status: entry.status.clone(),
            project_name: entry.project_name.clone(),
            computer_id: entry.computer_id.clone(),
            online: entry.online,
            reach: DirectoryReach::from(entry.reach.as_str()),
        })
        .collect()
}

#[cfg(test)]
#[path = "session_directory_tests.rs"]
mod tests;
