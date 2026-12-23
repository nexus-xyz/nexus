//! The projects a phone may start a session in, and how each starts: from the project's stored defaults, its last
//! session here, and this computer's agents and billing. On the desktop app's computer (`nexus devices serve` while the
//! app is away), the projects and their defaults are the desktop's consent's, and the agents and billing this
//! computer's.

use std::path::Path;

use super::worker::hash;
use super::*;
use crate::device_link::consent_snapshot::Snapshot;
use crate::event::{PermissionMode, Project, SessionAgent, Via};
use crate::session_sync::Backend;
use crate::store::ThreadRecord;

/// One project as a phone's choice reads it.
struct Offered {
    /// The id the phone names it by.
    id: String,
    name: String,
    path: String,
    branch: Option<String>,
    /// Its stored start defaults (`Store::project_defaults`).
    defaults: Option<String>,
    /// This computer's project in that folder: its last session gives the rest.
    local: Option<String>,
}

/// What each project's choice reads from this computer.
struct Here<'a> {
    subscriptions: bool,
    native: &'a settings::NativeChoices,
    subsessions: bool,
}

impl Api {
    /// The projects a phone may start in, and every agent's choices here. `consent`: the desktop app's computer's.
    pub(super) async fn phone_projects(
        &self,
        backend: &dyn Backend,
        consent: Option<&Snapshot>,
    ) -> Result<(Vec<ProjectChoice>, Vec<AgentChoices>)> {
        let (projects, agents, _) = self.phone_start_choices(backend, consent, None).await?;
        Ok((projects, agents))
    }

    /// Also returns the selected project's explicitly saved mode. A handoff can pick a different agent.
    pub(super) async fn phone_start_choices(
        &self,
        backend: &dyn Backend,
        consent: Option<&Snapshot>,
        selected: Option<&str>,
    ) -> Result<(Vec<ProjectChoice>, Vec<AgentChoices>, Option<PermissionMode>)> {
        // Not `overview`: it waits for every agent's model list, and `execution_choices` reads those again. The two in a
        // row outlast the phone's request.
        let (stored, native, subscriptions) = tokio::join!(
            crate::api::blocking({
                let wb = self.workbench().clone();
                move || wb.projects()
            }),
            self.execution_choices(None),
            self.subscriptions_in_time(),
        );
        let (stored, native) = (stored?, native?);
        if !self.workbench().sync_current(backend) {
            return Err("Account changed.".into());
        }
        let wb = self.workbench();
        let offered = match consent {
            Some(consent) => desktop_offered(&stored, consent),
            None => {
                let mut offered = Vec::new();
                for project in stored.iter().filter(|p| !p.archived).take(100) {
                    offered.push(Offered {
                        id: project.id.clone(),
                        name: project.name.clone(),
                        path: project.path.clone(),
                        branch: project.branch.clone(),
                        defaults: wb.store().project_defaults(&project.id)?,
                        local: Some(project.id.clone()),
                    });
                }
                offered
            }
        };
        let here = Here {
            subscriptions,
            native: &native,
            subsessions: wb.config().subsessions,
        };
        let identity = backend.identity();
        let mut choices = Vec::new();
        let mut selected_mode = None;
        for project in offered {
            let prior = match &project.local {
                Some(local) => wb.store().computer_prior(&identity.scope, &identity.user, local)?,
                None => None,
            };
            if let Some((choice, saved_mode)) = choice(&here, project, prior.as_ref())? {
                if selected == Some(choice.id.as_str()) {
                    selected_mode = saved_mode;
                }
                choices.push(choice);
            }
        }
        Ok((choices, native.agents, selected_mode))
    }
}

/// The desktop's projects, each with this computer's project in the same folder when there is one (`local`). Its
/// branch is that project's, or git's.
fn desktop_offered(local: &[Project], consent: &Snapshot) -> Vec<Offered> {
    consent
        .projects
        .iter()
        .map(|project| {
            let here = local.iter().find(|local| local.path == project.path);
            Offered {
                id: project.id.clone(),
                name: project.name.clone(),
                path: project.path.clone(),
                branch: match here {
                    Some(here) => here.branch.clone(),
                    None => crate::git::branch(Path::new(&project.path)),
                },
                defaults: project.defaults.clone(),
                local: here.map(|here| here.id.clone()),
            }
        })
        .collect()
}

/// The phone's choice for `project`, from `prior`, its last session here. None when a phone may not start there: its
/// launch agent is unknown or missing here, or it has no safe implicit mode.
fn choice(
    here: &Here,
    project: Offered,
    prior: Option<&ThreadRecord>,
) -> Result<Option<(ProjectChoice, Option<PermissionMode>)>> {
    let Some(defaults) = crate::project_defaults::phone_defaults(project.defaults) else {
        return Ok(None);
    };
    // An agent the phone can't start is no project's choice there: the next, else Claude Code.
    let offered = |agent: &SessionAgent| settings::phone_offers(*agent);
    let agent = defaults
        .agent
        .filter(offered)
        .or_else(|| prior.map(|p| p.summary.agent).filter(offered))
        .unwrap_or(SessionAgent::Claude);
    if !here.native.installed.contains(&agent) {
        return Ok(None);
    }
    let previous = prior.filter(|p| p.summary.agent == agent);
    let model = if defaults.agent == Some(agent) {
        defaults.model.clone()
    } else {
        previous.and_then(|p| p.summary.model.clone())
    };
    let via = previous
        .map(|p| p.summary.via)
        .filter(|v| *v != Via::Subscription || here.subscriptions)
        .unwrap_or(Via::Nexus);
    let Ok(mode) = start_mode(agent, defaults.mode) else {
        return Ok(None);
    };
    let start = StartSettings {
        agent: agent.as_str().into(),
        model: model.clone(),
        via: via.as_str().into(),
        permission_mode: mode.as_str().into(),
        effort: previous
            .filter(|p| p.summary.model == model)
            .and_then(|p| p.summary.effort)
            .map(|e| e.as_str().into()),
        workspace: match defaults.workspace {
            Some(crate::project_defaults::Workspace::Worktree) if project.branch.is_some() => "worktree",
            _ => "folder",
        }
        .into(),
    };
    let agents = &here.native.agents;
    let route = agents.iter().find(|a| a.agent == agent).and_then(|a| {
        a.routes.iter().find(|r| {
            r.via == via
                && if via == Via::Nexus {
                    r.payer == BillingPayer::Gateway
                } else {
                    match here.native.logins.iter().find(|(a, _)| *a == agent).map(|(_, l)| l) {
                        Some(nexus_client::local_agents::Login::Plan) => r.payer == BillingPayer::Plan,
                        Some(nexus_client::local_agents::Login::ApiKey) => r.payer == BillingPayer::ApiKey,
                        _ => false,
                    }
                }
        })
    });
    let payer = Some(
        route
            .map(|r| Payer {
                kind: match r.payer {
                    BillingPayer::Plan => PayerKind::Plan,
                    BillingPayer::ApiKey => PayerKind::ApiKey,
                    BillingPayer::Gateway => PayerKind::Gateway,
                },
                label: r.label.clone(),
                detail: r.detail.clone(),
            })
            .unwrap_or(Payer {
                kind: PayerKind::Unknown,
                label: "Payer could not be verified".into(),
                detail: Some("Check this agent's billing on the computer.".into()),
            }),
    );
    let revision = hash(
        &serde_json::to_vec(&(
            &project.id,
            &project.path,
            &start,
            // What a start from here gets: `CreateArgs::orchestration` is None, so the computer's switch.
            here.subsessions,
            agents,
            &payer,
        ))
        .map_err(|_| "Could not read project choices.")?,
    );
    let choice = ProjectChoice {
        id: project.id,
        name: project.name,
        location_hint: Path::new(&project.path)
            .file_name()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        revision,
        settings: start,
        payer,
    };
    Ok(Some((choice, defaults.mode)))
}

pub(super) fn start_mode(agent: SessionAgent, saved: Option<PermissionMode>) -> Result<PermissionMode> {
    match saved {
        Some(mode) => Ok(mode),
        None => crate::start_resolver::rules::unchosen_mode(agent),
    }
}

#[cfg(all(test, feature = "muse"))]
mod tests {
    use super::*;

    #[test]
    fn a_phone_project_offers_muse_plan_without_a_mode_and_keeps_an_explicit_mode() {
        let native = settings::NativeChoices {
            agents: vec![],
            logins: vec![],
            installed: vec![SessionAgent::Muse],
        };
        let here = Here {
            subscriptions: true,
            native: &native,
            subsessions: false,
        };
        let phone_choice = |defaults: &str| {
            choice(
                &here,
                Offered {
                    id: "project".into(),
                    name: "Project".into(),
                    path: "/project".into(),
                    branch: None,
                    defaults: Some(defaults.into()),
                    local: None,
                },
                None,
            )
            .expect("project choices")
        };
        let (implicit, unset) = phone_choice(r#"{"agent":"muse"}"#).expect("project choice");
        assert_eq!(unset, None);
        assert_eq!(implicit.settings.agent, "muse");
        assert_eq!(implicit.settings.permission_mode, "plan");
        let (explicit, saved) = phone_choice(r#"{"agent":"muse","mode":"default"}"#).expect("project choice");
        assert_eq!(saved, Some(PermissionMode::Default));
        assert_eq!(explicit.settings.permission_mode, "default");
        assert!(phone_choice(r#"{"agent":"muse","mode":"future"}"#).is_none());
    }
}
