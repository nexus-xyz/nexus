//! `project.link_folder` and `project.unlink_folder` for an agent (`WindowCommand::LinkFolder`, `UnlinkFolder`): the
//! window puts a folder on this computer in a Gateway project, or takes it out, as Import's Link does
//! (`sidebar_groups.rs`). The pick goes into `project-groups.json`, then `link_project_folders` sends it to the store as
//! a manual link, so the folder is that project's own copy here.

use crate::models::projects_mode::{PROBE_DEADLINE, ProjectsEvent};
use crate::project_groups;
use futures::channel::oneshot;
use gpui_kit::{App, Context, Window};
use nexus_workbench::app_actions::{WindowCommand, window};
use nexus_workbench::linked::{OrchCode, OrchError};
use serde_json::{Value, json};

use super::{AgentReply, Workspace};
use crate::code::CodeProject;

/// An undo refused because a newer pick or drop of the folder came since the change it undoes.
const STALE_UNDO: &str =
    "The folder's project changed since that step, so this undo would put back an old pick. Nothing changed.";

/// Why the window refuses to link `local` to `gateway` (None: unlink), given what it knows: whether it is in Gateway
/// mode, whether the organization's `project-groups.json` is read (before the account read it has nowhere to save),
/// the Gateway projects it lists (None before the first list), and this computer's projects. `gateway`'s flag is an
/// undo's restore: it puts back a pick the person had, so the project need not be listed now.
pub(super) fn refusal(
    gateway_mode: bool,
    groups_read: bool,
    listed: Option<&[&str]>,
    projects: &[CodeProject],
    local: &str,
    gateway: Option<(&str, bool)>,
) -> Option<OrchError> {
    let bad = |message: String| Some(OrchError::new(OrchCode::BadInput, message));
    if !gateway_mode {
        return bad("This window shows projects in Local mode: it has no Gateway projects to link to.".into());
    }
    let not_yet = |message: &str| Some(OrchError::new(OrchCode::Failed, message));
    if !groups_read {
        return not_yet(
            "This window has not read its organization yet, so a link could not be saved. Try again in a moment.",
        );
    }
    let restore = gateway.is_some_and(|(_, restore)| restore);
    let listed = match listed {
        Some(listed) => listed,
        None if restore => &[],
        None => return not_yet("The Gateway project list has not loaded yet. Try again in a moment."),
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
        Some((gateway, false)) if !listed.contains(&gateway) => bad(format!(
            "No Gateway project in this organization has the id {gateway}. The ids: {}.",
            listed.join(", ")
        )),
        _ => None,
    }
}

/// `project.link_folder` for an agent (`windows/agent.rs`). The window reads the Gateway's projects every few minutes,
/// so a project made since the last read is not listed yet: before it refuses a project it does not list, the window
/// reads the list once more, then links or refuses.
pub(crate) fn for_agent(
    workspace: &mut Workspace,
    command: WindowCommand,
    reply: AgentReply,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let WindowCommand::LinkFolder {
        project_id,
        gateway_project_id,
        restore,
        if_rev,
    } = command.clone()
    else {
        return reply(workspace.on_window_command(&command, window, cx));
    };
    if !unlisted(workspace, &gateway_project_id, restore, cx) || workspace.projects_gateway().is_none() {
        return reply(workspace.on_window_command(&command, window, cx));
    }
    let before = Seen::of(workspace, &project_id, cx);
    let (sender, listed) = oneshot::channel();
    let mut sender = Some(sender);
    let subscription = cx.subscribe(
        &workspace.org_scope.projects_mode,
        move |_, _, event: &ProjectsEvent, _| {
            if matches!(event, ProjectsEvent::Listed)
                && let Some(sender) = sender.take()
            {
                let _ = sender.send(());
            }
        },
    );
    workspace.projects_reread(cx);
    // A read that never answers, or one dropped for another account, ends at the read's own deadline.
    let deadline = cx.background_executor().timer(PROBE_DEADLINE);
    cx.spawn(async move |this, cx| {
        futures::future::select(listed, Box::pin(deadline)).await;
        drop(subscription);
        let answer = this
            .update(cx, |workspace, cx| {
                match before.after_read(Seen::of(workspace, &project_id, cx)) {
                    Some(refused) => Err(refused),
                    None => link(workspace, &project_id, Some(&gateway_project_id), restore, if_rev, cx),
                }
            })
            .unwrap_or_else(|_| Err(window::unavailable()));
        reply(answer);
    })
    .detach();
}

/// A link that waited for the list answered that the read failed: the project may exist, so "no such project" would
/// mislead.
const READ_FAILED: &str = "This window could not read the Gateway's projects just now, so it can't tell whether that \
     project exists. Nothing changed. Try again in a moment.";
/// A link that waited for the list answered that the folder's project changed meanwhile, by a later call.
const PICK_CHANGED: &str = "The folder's project changed while this window read the Gateway's projects, so this link \
     would undo a later change. Nothing changed.";

/// What a waiting link checks before and after its read: the list's good reads, and the folder's pick revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Seen {
    pub(super) good_reads: u64,
    pub(super) pick_rev: Option<u64>,
}

impl Seen {
    fn of(workspace: &Workspace, local: &str, cx: &App) -> Self {
        Self {
            good_reads: workspace.org_scope.projects_mode.read(cx).good_reads(),
            pick_rev: workspace.groups.groups.gateway_link_rev(local),
        }
    }

    /// Why the link refuses after its read (`now`), before it links: no read gave a list (an error, offline, a timeout,
    /// or the probe dropped for another account), or another call changed the folder's pick while it waited.
    pub(super) fn after_read(self, now: Self) -> Option<OrchError> {
        if now.good_reads <= self.good_reads {
            return Some(OrchError::new(OrchCode::Failed, READ_FAILED));
        }
        (now.pick_rev != self.pick_rev).then(|| OrchError::new(OrchCode::Failed, PICK_CHANGED))
    }
}

/// Whether a link to `gateway` would be refused only because the window's Gateway list lacks it. An undo's restore
/// needs no listing, and before the first list the link waits for nothing: it is refused as not loaded.
fn unlisted(workspace: &Workspace, gateway: &str, restore: bool, cx: &App) -> bool {
    let mode = workspace.org_scope.projects_mode.read(cx);
    !restore
        && mode.mode().gateway()
        && mode
            .gateway_projects()
            .is_some_and(|listed| !listed.projects.iter().any(|project| project.id == gateway))
}

/// Link `local` to `gateway`, or unlink it with None. `restore` is an undo's: it puts back a pick whose project is no
/// longer listed. `if_rev` is an undo's too: the call changes nothing unless the folder's pick or drop is still at that
/// revision. Answers what changed and the project it was in before.
pub(super) fn link(
    workspace: &mut Workspace,
    local: &str,
    gateway: Option<&String>,
    restore: bool,
    if_rev: Option<u64>,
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
        workspace.groups.loaded(),
        listed.as_deref(),
        &workspace.projects,
        local,
        gateway.map(|id| (id, restore)),
    ) {
        return Err(refused);
    }
    // Another window may have changed the picks since this one read them: start from the file. The folder's project as
    // the file has it is what the call answers as `was`, which its undo goes back to: a pick here whose save failed is
    // on no disk yet.
    let mut on_disk = None;
    let read = |org: &str| {
        let read = project_groups::load(org);
        on_disk = read
            .as_ref()
            .ok()
            .map(|groups| groups.gateway_link(local).map(str::to_string));
        read
    };
    if let Some(notice) = workspace.groups.reread(read) {
        return Err(OrchError::new(OrchCode::Failed, notice));
    }
    // An undo puts the folder back only as the change it undoes left it: a newer pick or drop, from any window, stays.
    let stale_undo = || OrchError::new(OrchCode::Failed, STALE_UNDO);
    if let Some(expected) = if_rev
        && workspace.groups.groups.gateway_link_rev(local) != Some(expected)
    {
        return Err(stale_undo());
    }
    let shown = workspace.groups.groups.gateway_link(local).map(str::to_string);
    let mut was = on_disk.unwrap_or_else(|| shown.clone());
    let differs = shown.as_deref() != gateway;
    // An undo whose save fails leaves nothing behind: a pick kept unsaved would save with a later change, over a newer
    // pick another window made meanwhile, with no revision check then.
    let before_undo = if_rev.map(|_| (workspace.groups.groups.clone(), workspace.groups.unsaved));
    // A pick whose save failed, or one made before a failed first read, is still here unsaved (`GroupsState::reread`):
    // this call saves it, a retry of it included. What changed is the file's: a retry that writes this folder's pick
    // changed it, and an unlink of a pick that never saved changed nothing, so it has no undo (#2089).
    let mut changed = was.as_deref() != gateway;
    if differs || changed || workspace.groups.unsaved || workspace.groups.groups.has_changed_picks() {
        match (differs, gateway) {
            (false, _) => {}
            (true, Some(gateway)) => workspace.groups.groups.set_gateway_link(local, gateway),
            (true, None) => drop(workspace.groups.groups.remove_gateway_link(local)),
        }
        // The check above read the file before this save took its lock: the save checks again under the lock, so a
        // pick another window saved in between stays (#2099).
        if let Some(expected) = if_rev {
            workspace.groups.groups.expect_pick_rev(local, expected);
        }
        // A save that fails answers the failure: the agent must not report a link that is gone at the next launch.
        let saved = workspace
            .groups
            .save_with(project_groups::load, super::sidebar_groups::save_file);
        cx.notify();
        if let Some(notice) = saved {
            if let Some((groups, unsaved)) = before_undo {
                workspace.groups.groups = groups;
                workspace.groups.unsaved = unsaved;
                // Refused under the lock, as the check above refuses: the undo ends as it should, with no notice.
                if notice.contains(project_groups::PICK_CHANGED) {
                    return Err(stale_undo());
                }
            }
            workspace.notice = Some(notice.clone().into());
            return Err(OrchError::new(OrchCode::Failed, notice));
        }
        // The folder's project as the file had it when the save took its lock, not when this call read it: another
        // window's save in between is what an undo goes back to (#2099).
        if let Some(before) = workspace.groups.groups.pick_before_save(local) {
            was = before.map(str::to_string);
            changed = was.as_deref() != gateway;
        }
        workspace.link_project_folders(cx);
    }
    // The revision the groups file gave the folder's pick or drop: the store applies the write only when it is newer
    // than what it has (`project_links`). None for a folder never picked.
    let rev = workspace.groups.groups.gateway_link_rev(local);
    let mut answer = json!({"project_id": local, "was": was, "changed": changed, "scope": scope, "rev": rev});
    if let Some(gateway) = gateway {
        answer["gateway_project_id"] = json!(gateway);
        // The link's repository, as the window's links name it (`project_store::auto_links`), so the store writes it
        // before the action answers. From the folder: an undo's project may be listed no more, and then the window
        // sends no link for it.
        let folder = workspace.projects.iter().find(|project| project.id == local);
        answer["repo_key"] = json!(
            folder
                .and_then(|folder| crate::models::project_store::remotes_key(&folder.remotes))
                .unwrap_or_default()
        );
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "agent_folder_link_tests.rs"]
mod tests;
