//! The rules of a start that a form also needs while the person fills it in. The resolver and the desktop's New session
//! form call the same functions, so a form shows what the start will be. `picks` are the person's last ones, in the
//! shape the desktop saves (`newSession` in its settings).

use nexus_client::agents::Route;
use nexus_protocol::start::StartSource;
use serde_json::Value;

use crate::agent_models::{Model, levels};
use crate::cloud_agent::cloud_agent;
use crate::event::{Effort, PermissionMode, SessionAgent, Via};
use crate::harness::{EVERY_MODE, harness};
use crate::project_defaults::{ProjectDefaults, Workspace};

fn pick<'a>(picks: &'a Value, path: &[&str]) -> Option<&'a str> {
    path.iter().try_fold(picks, |value, key| value.get(key))?.as_str()
}

/// The project's agent, else the one the person picked last. One that this system does not run counts as none.
pub fn saved_agent(picks: &Value, defaults: &ProjectDefaults) -> Option<(SessionAgent, StartSource)> {
    let supported = |agent: &SessionAgent| agent.supported_on_current_platform();
    let project = defaults.agent.filter(supported);
    let person = || pick(picks, &["agent"]).and_then(SessionAgent::parse).filter(supported);
    project
        .map(|agent| (agent, StartSource::Project))
        .or_else(|| Some((person()?, StartSource::Person)))
}

/// The agent of a first start: Claude. When it is known to be missing, the first coding agent that is installed.
/// `installed` is None while that is not known.
pub fn first_agent(installed: impl Fn(SessionAgent) -> Option<bool>) -> SessionAgent {
    let ready = |agent: &SessionAgent| {
        !matches!(agent, SessionAgent::Claude | SessionAgent::Nexus)
            && agent.supported_on_current_platform()
            && installed(*agent) == Some(true)
    };
    match installed(SessionAgent::Claude) {
        Some(false) => SessionAgent::ALL.into_iter().find(ready),
        _ => None,
    }
    .unwrap_or(SessionAgent::Claude)
}

/// The agent whose own mode pick counts. None: it has every mode, and those agents share one pick.
pub fn mode_preference_agent(agent: SessionAgent) -> Option<SessionAgent> {
    let offered = harness(agent).offered_modes();
    EVERY_MODE.iter().any(|mode| !offered.contains(mode)).then_some(agent)
}

/// The mode for a start surface that has no saved picks and did not receive a mode.
pub(crate) fn unchosen_mode(agent: SessionAgent) -> Result<PermissionMode, String> {
    let behavior = harness(agent);
    implicit_mode(behavior.offered_modes(), behavior.default_mode()).ok_or_else(|| {
        let (manual, _) = nexus_session_types::mode_words::mode_words(agent, PermissionMode::Default);
        format!(
            "Choose a permission mode for {}. Its default mode is more permissive than {manual}.",
            behavior.label()
        )
    })
}

fn implicit_mode(offered: &[PermissionMode], default: PermissionMode) -> Option<PermissionMode> {
    if offered.contains(&PermissionMode::Default) {
        return Some(PermissionMode::Default);
    }
    (default.rank() <= PermissionMode::Default.rank()).then_some(default)
}

/// The permission mode: the project's, else the person's last pick. One that `agent` does not have gives its default.
pub fn saved_mode(picks: &Value, defaults: &ProjectDefaults, agent: SessionAgent) -> (PermissionMode, StartSource) {
    let saved = match mode_preference_agent(agent) {
        Some(agent) => pick(picks, &["agentModes", agent.as_str()]),
        None => pick(picks, &["mode"]),
    };
    let person = || Some((saved.and_then(PermissionMode::parse)?, StartSource::Person));
    defaults
        .mode
        .map(|mode| (mode, StartSource::Project))
        .or_else(person)
        .filter(|(mode, _)| harness(agent).offered_modes().contains(mode))
        .unwrap_or((harness(agent).default_mode(), StartSource::Default))
}

/// The model and effort saved for `agent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedModel {
    /// None: the agent's default.
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub from: StartSource,
}

/// The project's model when its default is `agent`, else the person's last pick for it. A model and its effort are
/// saved as a pair, so another model drops the effort. Auto has none.
pub fn saved_model(picks: &Value, defaults: &ProjectDefaults, agent: SessionAgent) -> SavedModel {
    let pair = |field| pick(picks, &["models", agent.as_str(), field]);
    let (model, keeps_effort) = defaults.model_for(agent, pair("model").map(String::from));
    let auto = model.as_deref().is_some_and(levels::is_auto);
    SavedModel {
        effort: pair("effort").and_then(Effort::parse).filter(|_| keeps_effort && !auto),
        from: match (&model, keeps_effort) {
            (_, false) => StartSource::Project,
            (Some(_), true) => StartSource::Person,
            (None, true) => StartSource::Default,
        },
        model,
    }
}

/// Whether a start leaves out the saved `model`, with its effort: each of OpenCode's routes has its own models, and
/// `route` lists those of the one that pays. An empty list is not known yet.
pub fn drops_model(agent: SessionAgent, model: &str, route: &[Model]) -> bool {
    agent.as_str() == "opencode"
        && !levels::is_auto(model)
        && !route.is_empty()
        && !route.iter().any(|listed| listed.id == model)
}

/// Whether a start works in a new worktree: the project's choice, else the person's last one, else it does.
pub fn saved_worktree(picks: &Value, defaults: &ProjectDefaults) -> (bool, StartSource) {
    if let Some(workspace) = defaults.workspace {
        return (workspace == Workspace::Worktree, StartSource::Project);
    }
    match pick(picks, &["workspace"]) {
        Some("folder") => (false, StartSource::Person),
        Some("worktree") => (true, StartSource::Person),
        _ => (true, StartSource::Default),
    }
}

/// Where a start can work: `[false]` is the project's folder only, `[true]` a new worktree only. `shared` is a folder
/// that another session works in. A repository without a commit has nothing to start a worktree from.
pub fn worktree_choices(git: bool, has_commit: bool, shared: bool) -> &'static [bool] {
    match (git, shared, has_commit) {
        (true, true, _) => &[true],
        (true, false, true) => &[false, true],
        _ => &[false],
    }
}

/// The branch a worktree starts from: main, even when the repository's default or checked-out branch is another. A
/// repository without main keeps its own default, the first base.
pub fn usual_base(bases: &[String]) -> Option<&String> {
    let named = |name: &str| bases.iter().find(|base| *base == name);
    named("origin/main").or_else(|| named("main")).or(bases.first())
}

/// Whether `agent` runs on its own plan only: Gateway has no route for it.
pub fn plan_only(agent: SessionAgent) -> bool {
    agent
        .coding()
        .is_some_and(|coding| coding.entry().billing.gateway.is_none())
        && cloud_agent(agent).refused(Via::Nexus).is_some()
}

/// What decides who pays for a start that names nobody.
#[derive(Debug, Clone, Copy, Default)]
pub struct Paying<'a> {
    /// No Nexus account.
    pub signed_out: bool,
    /// The organization lets sessions run on a person's own plan.
    pub plans_allowed: bool,
    /// Nobody said yet if it does. The plan is then no wrong guess: the launch asks, and a refusal costs nothing.
    pub plans_unheard: bool,
    /// Gateway's answer to `GET /v1/agents/access`.
    pub access: Option<&'a Value>,
    /// The person's pick for the agent.
    pub picked: Option<Via>,
    /// Gateway picks the agent too.
    pub any_agent: bool,
    /// The start makes a cloud machine.
    pub on_cloud: bool,
    /// The person has a plan of the agent's that the start can run on.
    pub has_plan: bool,
}

/// Who pays for a start of `agent`.
pub fn usual_payer(agent: SessionAgent, paying: &Paying) -> (Via, StartSource) {
    use StartSource::{Default, Person, Policy};
    if paying.signed_out || plan_only(agent) {
        return (Via::Subscription, Default);
    }
    if agent == SessionAgent::Nexus {
        return (Via::Nexus, Default);
    }
    if paying.plans_unheard {
        match paying.picked {
            Some(Via::Subscription) => return (Via::Subscription, Person),
            None if paying.has_plan => return (Via::Subscription, Default),
            _ => {}
        }
    }
    // The agent signs in on the machine itself, so its plan is the default only when the person has one.
    if paying.on_cloud && paying.picked.is_none() && cloud_agent(agent).device_sign_in() {
        let plan = paying.plans_allowed && paying.has_plan;
        return (if plan { Via::Subscription } else { Via::Nexus }, Default);
    }
    if paying.any_agent {
        let plan = paying.plans_allowed;
        return (if plan { Via::Subscription } else { Via::Nexus }, Person);
    }
    match paying.picked {
        Some(Via::Subscription) if !paying.plans_allowed => (Via::Nexus, Policy),
        Some(via) => (via, Person),
        None => match gateways_route(paying.access.filter(|_| paying.plans_allowed), agent) {
            // Nobody chose to pay for it, and the person has a plan that can.
            (Via::Nexus, Default) if paying.plans_allowed && paying.has_plan && plan_runs(paying.access, agent) => {
                (Via::Subscription, Default)
            }
            route => route,
        },
    }
}

/// Whether Gateway lets `agent` run on a plan. Without its answer, nothing speaks against it.
fn plan_runs(access: Option<&Value>, agent: SessionAgent) -> bool {
    agent.coding().is_some_and(|coding| {
        let entry = nexus_client::agent_setup::agent_entry(access, coding);
        nexus_client::agent_setup::route_of(&entry, Route::Subscription)
            .is_none_or(|route| route["available"] != Value::Bool(false))
    })
}

/// The route when the person picked none. Without Gateway's answer (`access`) it is the organization's. Else the one
/// Gateway keeps for them; else the plan when Gateway's own route cannot run and the plan can; else Gateway's default.
pub fn gateways_route(access: Option<&Value>, agent: SessionAgent) -> (Via, StartSource) {
    let (Some(answer), Some(coding)) = (access, agent.coding()) else {
        return (Via::Nexus, StartSource::Default);
    };
    let entry = nexus_client::agent_setup::agent_entry(Some(answer), coding);
    let chosen = match entry["route"].as_str() {
        Some("subscription") => Via::Subscription,
        _ => Via::Nexus,
    };
    if entry["from"] == "preference" {
        return (chosen, StartSource::Person);
    }
    let available =
        |route| nexus_client::agent_setup::route_of(&entry, route).map(|view| view["available"] != Value::Bool(false));
    let no_key = available(Route::Gateway) == Some(false) && available(Route::Subscription) != Some(false);
    let via = if no_key { Via::Subscription } else { chosen };
    (via, StartSource::Default)
}

#[cfg(test)]
mod implicit_mode_tests {
    use super::*;

    #[test]
    fn the_start_keeps_manual_when_the_agent_offers_it() {
        assert_eq!(harness(SessionAgent::Claude).default_mode(), PermissionMode::Auto);
        assert_eq!(unchosen_mode(SessionAgent::Claude), Ok(PermissionMode::Default));
    }

    #[test]
    fn the_agent_default_cannot_grant_more_than_manual() {
        assert_eq!(
            implicit_mode(&[PermissionMode::Plan, PermissionMode::Auto], PermissionMode::Auto),
            None
        );
    }

    #[cfg(feature = "muse")]
    #[test]
    fn muse_starts_in_manual_or_the_saved_mode() {
        assert_eq!(unchosen_mode(SessionAgent::Muse), Ok(PermissionMode::Default));
        let picks = serde_json::json!({"mode": "default"});
        let (mode, _) = saved_mode(&picks, &ProjectDefaults::default(), SessionAgent::Muse);
        assert_eq!(mode, PermissionMode::Default);
    }
}
