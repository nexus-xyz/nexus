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
    /// The organization lets a plan pay. None: nobody said yet, and the launch asks.
    subscriptions: Option<bool>,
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
            self.subscriptions_heard(),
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
            // The organization's key paid there only until the plan resets. A new session starts on the plan.
            let prior = prior.map(|mut prior| {
                crate::nexus_takeover::as_on_the_plan(wb, &mut prior.summary);
                prior.summary.via = crate::plan_then_key::lasting_payer(wb, &prior.summary).via;
                prior
            });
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

fn on_plan(native: &settings::NativeChoices, agent: SessionAgent) -> bool {
    let plan = nexus_client::local_agents::Login::Plan;
    native
        .logins
        .iter()
        .any(|(known, login)| *known == agent && *login == plan)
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
        .filter(|v| *v != Via::Subscription || here.subscriptions != Some(false))
        // Nobody chose to pay for it: the person's plan does, when it is connected.
        .unwrap_or(match here.subscriptions != Some(false) && on_plan(here.native, agent) {
            true => Via::Subscription,
            false => Via::Nexus,
        });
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

#[cfg(test)]
mod tests {
    use nexus_client::local_agents::Login;

    use super::*;

    fn phone_choice(defaults: &str, installed: Vec<SessionAgent>) -> Option<(ProjectChoice, Option<PermissionMode>)> {
        phone_choice_on(defaults, installed, vec![], Some(true))
    }

    fn phone_choice_on(
        defaults: &str,
        installed: Vec<SessionAgent>,
        logins: Vec<(SessionAgent, Login)>,
        subscriptions: Option<bool>,
    ) -> Option<(ProjectChoice, Option<PermissionMode>)> {
        let native = settings::NativeChoices {
            agents: vec![],
            logins,
            installed,
        };
        let here = Here {
            subscriptions,
            native: &native,
            subsessions: false,
        };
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
    }

    /// The first session of a project from the phone: the connected plan pays, also while nobody said if it may.
    #[test]
    fn a_first_phone_session_runs_on_the_connected_plan() {
        let claude = SessionAgent::Claude;
        for (login, allowed, pays) in [
            (Login::Plan, Some(true), "subscription"),
            (Login::Plan, None, "subscription"),
            (Login::Plan, Some(false), "nexus"),
            (Login::SignedOut, Some(true), "nexus"),
            (Login::ApiKey, Some(true), "nexus"),
        ] {
            let choice = phone_choice_on(r#"{"agent":"claude"}"#, vec![claude], vec![(claude, login)], allowed);
            let (choice, _) = choice.expect("project choice");
            assert_eq!(choice.settings.via, pays, "{login:?} {allowed:?}");
        }
    }

    #[test]
    fn a_phone_project_uses_a_safe_implicit_mode_and_keeps_an_explicit_mode() {
        let choice = |defaults| phone_choice(defaults, vec![SessionAgent::Codex]);
        let (implicit, unset) = choice(r#"{"agent":"codex"}"#).expect("project choice");
        assert_eq!(unset, None);
        assert_eq!(implicit.settings.agent, "codex");
        assert_eq!(implicit.settings.permission_mode, "default");
        let (explicit, saved) = choice(r#"{"agent":"codex","mode":"plan"}"#).expect("project choice");
        assert_eq!(saved, Some(PermissionMode::Plan));
        assert_eq!(explicit.settings.permission_mode, "plan");
        assert!(choice(r#"{"agent":"codex","mode":"future"}"#).is_none());
    }

    #[cfg(any(feature = "copilot", feature = "muse", feature = "vibe"))]
    #[test]
    fn a_saved_agent_without_session_sync_falls_back_on_the_phone() {
        let agents: Vec<_> = SessionAgent::ALL
            .into_iter()
            .filter(|&agent| !crate::session_sync::syncs(agent))
            .collect();
        assert!(!agents.is_empty());
        for agent in agents {
            assert!(!settings::phone_offers(agent), "{agent:?}");
            let defaults = serde_json::json!({"agent": agent, "model": "saved-model"}).to_string();
            let (fallback, _) = phone_choice(&defaults, vec![SessionAgent::Claude, agent]).expect("fallback choice");
            assert_eq!(fallback.settings.agent, "claude");
            assert_eq!(fallback.settings.model, None);
        }
    }
}
