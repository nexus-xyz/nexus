//! How a new session starts: what the caller asked for, then the project's settings, then what the person picked last,
//! then the defaults. It is the core protocol's `resolveSessionStart` (docs/protocol, "Starting a session"), and it
//! follows the desktop's New session form. `contract/session-start.json` holds the cases that both must agree on.
//!
//! The rules read nothing: a caller reads [`StartFacts`] first. A value the caller asked for is used or refused, never
//! replaced.
#![expect(
    clippy::result_large_err,
    reason = "a refusal is the protocol's own error, built once for a start"
)]

mod account;
mod create;
mod facts;
mod gather;
mod model;
mod payer;
pub mod rules;
mod scheduled;
mod workspace;

pub use create::{NotStarted, Started, request_id};
pub use facts::{AgentFacts, PlanAccount, ProjectFacts, SavedProvider, StartFacts};
pub use model::DEFAULT;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::rows::{Place, PlaceKind};
use nexus_protocol::start::{
    Choice, PlaceChoice, ResolveSessionStartAnswer, SessionStart, StartChoices, StartIntent, StartPlace, StartSource,
    StartText,
};
pub use payer::route_id;
use rules::{first_agent, saved_agent, saved_mode};
pub(crate) use scheduled::{Asked, Runner};

use crate::event::{PermissionMode, SessionAgent};
use crate::harness::{EVERY_MODE, harness};

/// The start that `intent` gets, and what the caller may pick instead.
pub fn resolve(intent: &StartIntent, facts: &StartFacts) -> Result<ResolveSessionStartAnswer, ErrorObject> {
    let places = places(facts);
    let place = place(intent, facts, &places)?;
    let elsewhere = runs_elsewhere(&place, facts);

    let offered = agents(intent, facts, elsewhere);
    let (agent, agent_from) = agent(intent, facts, elsewhere, &offered)?;
    let defaults = &facts.project.defaults;
    let any_agent = facts.picks["autoAny"] == true
        && !facts.signed_out
        && defaults.agent.is_none()
        && intent.agent.is_none()
        && intent.model.is_none();
    account::check(intent, facts, agent, elsewhere)?;
    let asked = account::payer(intent, agent);
    let payer = payer::resolve(facts, asked.as_deref(), agent, any_agent, elsewhere)?;
    let plan_account = account::resolve(intent, facts, agent, &payer, elsewhere)?;
    let catalog = model::Catalog::of(facts, agent, &payer);
    let (model, effort) = model::resolve(intent, facts, agent, any_agent, &catalog)?;
    let works = workspace::resolve(facts, intent, elsewhere, payer.saved.is_some())?;
    let mode = mode(intent, facts, agent)?;

    let choice = |value: &str, name: &str| Choice {
        value: value.into(),
        name: name.into(),
    };
    Ok(ResolveSessionStartAnswer {
        account: None,
        choices: StartChoices {
            place: places,
            agent: offered
                .iter()
                .map(|agent| choice(agent.as_str(), crate::driver::label(*agent)))
                .collect(),
            model: catalog.choices(),
            effort: catalog.efforts(agent, model.value.as_deref()),
            mode: EVERY_MODE
                .iter()
                .filter(|mode| harness(agent).offered_modes().contains(mode))
                .map(|mode| choice(mode.as_str(), mode_name(*mode)))
                .collect(),
            provider: payer::choices(facts, agent, elsewhere),
            worktree: works.worktree_choices,
            more_bases: !works.bases.is_empty() && workspace::more_bases(facts),
            base: works.bases,
        },
        start: SessionStart {
            place,
            agent: text(Some(agent.as_str()), agent_from),
            model,
            effort,
            mode,
            provider: text(Some(payer.id(agent).as_str()), payer.from.clone()),
            plan_account: Some(plan_account),
            worktree: works.worktree,
            base: works.base,
            branch: works.branch,
            review: works.review,
        },
    })
}

/// The agent that [`resolve`] starts. None: it refuses the place or the agent.
fn starting_agent(intent: &StartIntent, facts: &StartFacts) -> Option<SessionAgent> {
    let place = place(intent, facts, &places(facts)).ok()?;
    let elsewhere = runs_elsewhere(&place, facts);
    let (agent, _) = agent(intent, facts, elsewhere, &agents(intent, facts, elsewhere)).ok()?;
    Some(agent)
}

/// A cloud start from this computer makes its machine; one on a cloud machine is already there.
fn runs_elsewhere(place: &StartPlace, facts: &StartFacts) -> bool {
    place.value.kind == PlaceKind::Cloud && !facts.on_cloud_machine
}

fn refused(param: &str, why: impl Into<String>) -> ErrorObject {
    ErrorObject::new("start_refused", why).with_param(param)
}

fn text(value: Option<impl Into<String>>, from: StartSource) -> StartText {
    StartText {
        value: value.map(Into::into),
        from,
    }
}

fn places(facts: &StartFacts) -> Vec<PlaceChoice> {
    let of = |kind, name: &str| PlaceChoice {
        value: Place {
            kind,
            machine: None,
            name: None,
            online: None,
        },
        name: name.into(),
    };
    if facts.on_cloud_machine {
        return vec![of(PlaceKind::Cloud, "This cloud machine")];
    }
    let cloud = facts.cloud.then(|| of(PlaceKind::Cloud, "Cloud"));
    std::iter::once(of(PlaceKind::Local, "This computer"))
        .chain(cloud)
        .collect()
}

/// A Gateway project's session runs in the cloud, unless the person keeps the project's sessions elsewhere or no cloud
/// machine can start. Any other folder's session runs beside the folder.
fn place(intent: &StartIntent, facts: &StartFacts, places: &[PlaceChoice]) -> Result<StartPlace, ErrorObject> {
    let may = |place: &Place| places.iter().any(|choice| choice.value == *place);
    if let Some(asked) = &intent.place {
        if !may(asked) {
            return Err(refused("where", "A session cannot start there from this machine."));
        }
        return Ok(StartPlace {
            value: asked.clone(),
            from: StartSource::Asked,
        });
    }
    let here = &places[0].value;
    let (wanted, from) = match &facts.kept_place {
        Some(kept) => (kept.clone(), StartSource::Person),
        None if facts.project.in_gateway && facts.cloud => {
            let kind = PlaceKind::Cloud;
            (
                Place {
                    kind,
                    machine: None,
                    name: None,
                    online: None,
                },
                StartSource::Default,
            )
        }
        None => (here.clone(), StartSource::Default),
    };
    Ok(match may(&wanted) {
        true => StartPlace { value: wanted, from },
        false => StartPlace {
            value: here.clone(),
            from: StartSource::Policy,
        },
    })
}

/// The agents a caller may pick. A cloud machine installs its own.
fn agents(intent: &StartIntent, facts: &StartFacts, elsewhere: bool) -> Vec<SessionAgent> {
    SessionAgent::ALL
        .into_iter()
        .filter(|agent| runs(intent, facts, *agent, elsewhere) && (elsewhere || facts.installed(*agent)))
        .collect()
}

/// Whether `agent` can run a session there, installed or not. Without a Nexus account, an agent with no plan of its own
/// runs only on a saved provider that the caller names.
fn runs(intent: &StartIntent, facts: &StartFacts, agent: SessionAgent, elsewhere: bool) -> bool {
    let remote = elsewhere || facts.on_cloud_machine;
    let pays = |provider: &SavedProvider| {
        intent.provider.as_deref() == Some(provider.id.as_str()) && provider.agents.contains(&agent)
    };
    agent.supported_on_current_platform()
        && !(remote && harness(agent).session_features().local_only)
        && (!facts.signed_out || harness(agent).offers_local_plan() || facts.providers.iter().any(pays))
}

fn agent(
    intent: &StartIntent,
    facts: &StartFacts,
    elsewhere: bool,
    offered: &[SessionAgent],
) -> Result<(SessionAgent, StartSource), ErrorObject> {
    if let Some(asked) = &intent.agent {
        return SessionAgent::parse(asked)
            .filter(|agent| offered.contains(agent))
            .map(|agent| (agent, StartSource::Asked))
            .ok_or_else(|| refused("agent", format!("{asked} cannot run this session here.")));
    }
    let first = || first_agent(|agent| facts.agent(agent).map(|known| known.installed));
    match saved_agent(&facts.picks, &facts.project.defaults) {
        // It stays when it is not installed, so the start says what to install.
        Some((agent, from)) if runs(intent, facts, agent, elsewhere) => Ok((agent, from)),
        Some(_) => Ok((first(), StartSource::Policy)),
        None => Ok((first(), StartSource::Default)),
    }
}

fn mode(intent: &StartIntent, facts: &StartFacts, agent: SessionAgent) -> Result<StartText, ErrorObject> {
    let offered = harness(agent).offered_modes();
    if let Some(asked) = &intent.mode {
        return PermissionMode::parse(asked)
            .filter(|mode| offered.contains(mode))
            .map(|mode| text(Some(mode.as_str()), StartSource::Asked))
            .ok_or_else(|| refused("mode", format!("{} has no mode {asked}.", crate::driver::label(agent))));
    }
    let (mode, from) = saved_mode(&facts.picks, &facts.project.defaults, agent);
    Ok(text(Some(mode.as_str()), from))
}

fn mode_name(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Default => "Manual",
        PermissionMode::AcceptEdits => "Accept edits",
        PermissionMode::Plan => "Plan",
        PermissionMode::Auto => "Auto",
        PermissionMode::BypassPermissions => "Bypass permissions",
    }
}

#[cfg(test)]
mod tests;
