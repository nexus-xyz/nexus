//! Cloud children in their parent's tree. A local session's agent can start a child on a cloud machine
//! (`nexus_workbench::linked::cloud`). This computer keeps one row per such child: its Gateway session id (`cs_…`) and
//! its parent. The child's machine answers as any cloud machine, so its sessions arrive as a cloud project of their own.
//!
//! [`adopt`] files them under the parent instead: each session of the child's machine joins the parent's project as a
//! linked session of the parent, and keeps its machine. Before its machine was read (it sleeps, or it is not made yet),
//! the child shows as a stand-in row with the title it was started with. A machine project left empty goes away.

use nexus_workbench::event::ThreadSummary;
use nexus_workbench::linked::cloud::CloudChild;
use serde_json::json;

use super::{CodeProject, CodeSession};
use crate::machines::CloudView;

/// Files each of `children` under its parent in `projects` (see the module). A child whose parent is not listed here
/// (archived, deleted, or another organization's) stays where it is.
pub fn adopt(projects: &mut Vec<CodeProject>, children: &[CloudChild], machines: &[CloudView]) {
    let local_parent = |projects: &[CodeProject], id: &str| {
        projects
            .iter()
            .position(|project| project.machine.is_none() && project.sessions.iter().any(|session| session.id == id))
    };
    let mut adopted: Vec<(&CloudChild, Vec<CodeSession>)> = Vec::new();
    for child in children {
        if local_parent(projects, &child.parent_id).is_none() {
            continue;
        }
        let machine = machines
            .iter()
            .find(|machine| machine.info.session_id.as_deref() == Some(child.id.as_str()))
            .map(|machine| machine.id.clone());
        let mut moved = machine
            .as_deref()
            .map(|machine| take_machine_sessions(projects, machine))
            .unwrap_or_default();
        if moved.is_empty() {
            moved.extend(stand_in(child, machine));
        }
        adopted.push((child, moved));
    }
    for (child, sessions) in adopted {
        let Some(home) = local_parent(projects, &child.parent_id) else {
            continue;
        };
        let project_id = projects[home].id.clone();
        let ids: Vec<String> = sessions.iter().map(|session| session.id.clone()).collect();
        for mut session in sessions {
            if session.parent.as_ref().is_none_or(|parent| !ids.contains(parent)) {
                session.parent = Some(child.parent_id.clone());
            }
            session.project_id = project_id.clone();
            projects[home].sessions.push(session);
        }
    }
}

/// Every session of `machine`'s projects, taken out of them; the emptied projects go.
fn take_machine_sessions(projects: &mut Vec<CodeProject>, machine: &str) -> Vec<CodeSession> {
    let mut taken = Vec::new();
    for project in projects
        .iter_mut()
        .filter(|project| project.machine.as_deref() == Some(machine))
    {
        for mut session in project.sessions.drain(..) {
            session.machine = Some(machine.to_string());
            taken.push(session);
        }
    }
    projects.retain(|project| project.machine.as_deref() != Some(machine) || !project.sessions.is_empty());
    taken
}

/// The row of a child whose machine was not read: its title and agent as it was started, at rest, on `machine`.
fn stand_in(child: &CloudChild, machine: Option<String>) -> Option<CodeSession> {
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": child.id, "projectId": "", "title": child.title, "agent": child.agent.as_str(), "model": child.model,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": child.created_at, "updatedAt": child.created_at,
        "archived": false, "parentThreadId": child.parent_id,
    }))
    .ok()?;
    let mut session = CodeSession::of(summary);
    session.machine = machine;
    Some(session)
}

#[cfg(test)]
#[path = "cloud_children_tests.rs"]
pub(crate) mod tests;
