//! `project.link_folder` and `project.unlink_folder` for an agent (`WindowCommand::LinkFolder`, `UnlinkFolder`): the
//! window puts a folder on this computer in a Gateway project, or takes it out, as Import's Link does
//! (`sidebar_groups.rs`). The pick goes into `project-groups.json`, then `link_project_folders` sends it to the store as
//! a manual link, so the folder is that project's own copy here.

use gpui_kit::Context;
use nexus_workbench::linked::{OrchCode, OrchError};
use serde_json::{Value, json};

use super::Workspace;
use crate::code::CodeProject;

/// Why the window refuses to link `local` to `gateway` (None: unlink), given what it knows: whether it is in Gateway
/// mode, the Gateway projects it lists (None before the first list), and this computer's projects.
pub(super) fn refusal(
    gateway_mode: bool,
    listed: Option<&[&str]>,
    projects: &[CodeProject],
    local: &str,
    gateway: Option<&str>,
) -> Option<OrchError> {
    let bad = |message: String| Some(OrchError::new(OrchCode::BadInput, message));
    if !gateway_mode {
        return bad("This window shows projects in Local mode: it has no Gateway projects to link to.".into());
    }
    let Some(listed) = listed else {
        return Some(OrchError::new(
            OrchCode::Failed,
            "The Gateway project list has not loaded yet. Try again in a moment.",
        ));
    };
    match projects.iter().find(|project| project.id == local) {
        None => {
            return bad(format!(
                "No project on this computer in this window has the id {local}."
            ));
        }
        Some(project) if project.machine.is_some() => {
            return bad(format!(
                "{local} is on a server, not this computer: only folders here link."
            ));
        }
        Some(_) => {}
    }
    match gateway {
        Some(gateway) if !listed.contains(&gateway) => bad(format!(
            "No Gateway project in this organization has the id {gateway}. The ids: {}.",
            listed.join(", ")
        )),
        _ => None,
    }
}

/// Link `local` to `gateway`, or unlink it with None. Answers what changed and the project it was in before.
pub(super) fn link(
    workspace: &mut Workspace,
    local: &str,
    gateway: Option<&String>,
    cx: &mut Context<Workspace>,
) -> Result<Value, OrchError> {
    let mode = workspace.org_scope.projects_mode.read(cx);
    let scope = mode.scope().map(str::to_string);
    let listed: Option<Vec<&str>> = mode
        .gateway_projects()
        .map(|listed| listed.projects.iter().map(|project| project.id.as_str()).collect());
    let gateway = gateway.map(String::as_str);
    if let Some(refused) = refusal(
        mode.mode().gateway(),
        listed.as_deref(),
        &workspace.projects,
        local,
        gateway,
    ) {
        return Err(refused);
    }
    let was = workspace.groups.groups.gateway_link(local).map(str::to_string);
    let changed = was.as_deref() != gateway;
    if changed {
        match gateway {
            Some(gateway) => workspace.groups.groups.set_gateway_link(local, gateway),
            None => drop(workspace.groups.groups.remove_gateway_link(local)),
        }
        workspace.save_groups();
        workspace.link_project_folders(cx);
        cx.notify();
    }
    let mut answer = json!({"project_id": local, "was": was, "changed": changed, "scope": scope});
    if let Some(gateway) = gateway {
        answer["gateway_project_id"] = json!(gateway);
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "agent_folder_link_tests.rs"]
mod tests;
