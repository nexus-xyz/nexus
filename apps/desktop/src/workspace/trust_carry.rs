//! Trust carried to a cloud copy (`nexus_workbench::claude_trust`). A cloud machine that Gateway started for a Gateway
//! project clones the project's own folder, and that clone starts with no answer. When the person trusted the
//! project's own folder on this computer, the window writes Trust to the machine's copy. The person already trusted
//! this project's content here, and the cloud copy is a clone of the same project, made for them.
//!
//! The check runs after each sidebar listing (`code_recovery.rs`), so a machine started before this rule gets the
//! answer the next time it connects and lists its projects. It never changes an answer the copy has, and never carries
//! Don't trust or no answer.
//!
//! The cloud copy is read first. A read never wakes a sleeping machine (`nexus_remote::activity`): a sleeping one
//! answers `Asleep` and is checked again at the next listing. The write goes out only after that read answered.

use std::collections::HashSet;

use futures::future::join_all;
use gpui_kit::*;
use serde_json::json;

use super::Workspace;
use super::claude_trust::trust_reply;
use super::runs::Runs;
use crate::code::CodeProject;
use crate::project_groups::Groups;

const READ: &str = "wb_project_claude_trust";
const SET: &str = "wb_project_claude_trust_set";

/// A cloud machine's copy of a Gateway project, with the project's own folders on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CloudCopy {
    pub cloud: String,
    pub here: Vec<String>,
}

/// The copies on cloud machines that Gateway started for a project (`cloud_default::place_project_start`), each with
/// the folders here that the person put in that project. A copy with no such folder is left out.
pub(super) fn cloud_copies(groups: &Groups, projects: &[CodeProject]) -> Vec<CloudCopy> {
    projects
        .iter()
        .filter(|copy| !copy.empty_workspace)
        .filter_map(|copy| {
            let gateway = groups.gateway_machine(copy.machine.as_deref()?)?;
            let here: Vec<String> = projects
                .iter()
                .filter(|folder| folder.machine.is_none() && groups.gateway_link(&folder.id) == Some(gateway))
                .map(|folder| folder.id.clone())
                .collect();
            (!here.is_empty()).then(|| CloudCopy {
                cloud: copy.id.clone(),
                here,
            })
        })
        .collect()
}

/// Whether the cloud copy takes Trust: it has no answer, a folder here is trusted, and none here is Don't trust.
pub(super) fn carries(here: &[Option<bool>], cloud: Option<bool>) -> bool {
    cloud.is_none() && here.contains(&Some(true)) && !here.contains(&Some(false))
}

/// What one check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Carried {
    /// Nothing to do until the person trusts a copy again: the cloud copy has an answer, there is no trust to carry,
    /// or Trust was written.
    Settled,
    /// The cloud copy, or every folder here, did not answer (a sleeping machine): check at the next listing.
    Again,
}

/// Read the cloud copy, then the folders here, and write Trust to the cloud copy when [`carries`] says so.
pub(super) async fn carry(cloud: (String, Runs), here: Vec<(String, Runs)>) -> Carried {
    let (cloud_id, cloud_runs) = cloud;
    let Ok(answer) = trust_reply(cloud_runs.call(READ, json!({ "projectId": cloud_id }))).await else {
        return Carried::Again;
    };
    if answer.trusted.is_some() {
        return Carried::Settled;
    }
    let reads = here
        .iter()
        .map(|(id, runs)| trust_reply(runs.call(READ, json!({ "projectId": id }))));
    let answers: Vec<_> = join_all(reads)
        .await
        .into_iter()
        .filter_map(Result::ok)
        .map(|trust| trust.trusted)
        .collect();
    if answers.is_empty() {
        return Carried::Again;
    }
    if !carries(&answers, answer.trusted) {
        return Carried::Settled;
    }
    let set = json!({ "projectId": cloud_id, "trusted": true });
    match trust_reply(cloud_runs.call(SET, set)).await {
        Ok(_) => Carried::Settled,
        Err(error) => {
            log::warn!("could not carry trust to the cloud copy {cloud_id}: {error}");
            Carried::Again
        }
    }
}

/// The checks of this window: the cloud copies settled, and those being checked.
#[derive(Default)]
pub(super) struct TrustCarry {
    settled: HashSet<String>,
    running: HashSet<String>,
    /// Moves on each [`TrustCarry::recheck`], so a check that started before it settles nothing.
    round: u64,
}

impl TrustCarry {
    /// The person trusted a copy: check every cloud copy again at the next listing.
    pub(super) fn recheck(&mut self) {
        self.settled.clear();
        self.round += 1;
    }

    /// After a sidebar listing: start a check for each cloud copy that is not settled or being checked.
    pub(super) fn after_listing(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
        if workspace.is_local() {
            return;
        }
        for copy in cloud_copies(&workspace.groups.groups, &workspace.projects) {
            let state = &workspace.claude_trust.carry;
            if state.settled.contains(&copy.cloud) || state.running.contains(&copy.cloud) {
                continue;
            }
            let Some(cloud) = workspace.runs(&copy.cloud) else {
                continue;
            };
            let here: Vec<_> = copy
                .here
                .iter()
                .filter_map(|id| workspace.runs(id).map(|runs| (id.clone(), runs)))
                .collect();
            if here.is_empty() {
                continue;
            }
            let state = &mut workspace.claude_trust.carry;
            state.running.insert(copy.cloud.clone());
            let round = state.round;
            let id = copy.cloud;
            cx.spawn(async move |this, cx| {
                let carried = carry((id.clone(), cloud), here).await;
                this.update(cx, |this, _| {
                    let state = &mut this.claude_trust.carry;
                    state.running.remove(&id);
                    if carried == Carried::Settled && state.round == round {
                        state.settled.insert(id);
                    }
                })
                .ok();
            })
            .detach();
        }
    }
}

#[cfg(test)]
#[path = "trust_carry_tests.rs"]
mod tests;
