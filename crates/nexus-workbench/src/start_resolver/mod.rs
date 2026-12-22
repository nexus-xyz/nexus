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

mod facts;
mod gather;
mod model;
mod payer;
mod workspace;

pub use facts::{AgentFacts, ProjectFacts, SavedProvider, StartFacts};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::rows::{Place, PlaceKind};
use nexus_protocol::start::{
    Choice, PlaceChoice, ResolveSessionStartAnswer, SessionStart, StartChoices, StartIntent, StartPlace, StartSource,
    StartText,
};

use crate::event::{PermissionMode, SessionAgent};
use crate::harness::{EVERY_MODE, harness};

/// The start that `intent` gets, and what the caller may pick instead.
pub fn resolve(intent: &StartIntent, facts: &StartFacts) -> Result<ResolveSessionStartAnswer, ErrorObject> {
    let places = places(facts);
    let place = place(intent, facts, &places)?;
    // A cloud start from this computer makes its machine; one on a cloud machine is already there.
    let elsewhere = place.value.kind == PlaceKind::Cloud && !facts.on_cloud_machine;

    let offered = agents(facts, elsewhere);
    let (agent, agent_from) = agent(intent, facts, elsewhere, &offered)?;
    let defaults = &facts.project.defaults;
    let any_agent = facts.picks["autoAny"] == true
        && !facts.signed_out
        && defaults.agent.is_none()
        && intent.agent.is_none()
        && intent.model.is_none();
    let payer = payer::resolve(facts, intent.provider.as_deref(), agent, any_agent, elsewhere)?;
    let catalog = model::Catalog::of(facts, agent, &payer);
    let (model, effort) = model::resolve(intent, facts, agent, any_agent, &catalog)?;
    let works = workspace::resolve(facts, intent, elsewhere, payer.saved.is_some())?;
    let mode = mode(intent, facts, agent)?;

    let choice = |value: &str, name: &str| Choice {
        value: value.into(),
        name: name.into(),
    };
    Ok(ResolveSessionStartAnswer {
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
            worktree: works.worktree,
            base: works.base,
            branch: works.branch,
            review: works.review,
        },
    })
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
fn agents(facts: &StartFacts, elsewhere: bool) -> Vec<SessionAgent> {
    SessionAgent::ALL
        .into_iter()
        .filter(|agent| runs(facts, *agent, elsewhere) && (elsewhere || facts.installed(*agent)))
        .collect()
}

/// Whether `agent` can run a session there, installed or not.
fn runs(facts: &StartFacts, agent: SessionAgent, elsewhere: bool) -> bool {
    let remote = elsewhere || facts.on_cloud_machine;
    agent.supported_on_current_platform()
        && !(remote && harness(agent).session_features().local_only)
        && (!facts.signed_out || harness(agent).offers_local_plan())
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
    let supported = |agent: &SessionAgent| agent.supported_on_current_platform();
    let project = facts.project.defaults.agent.filter(supported);
    let person = facts.pick(&["agent"]).and_then(SessionAgent::parse).filter(supported);
    let named = project
        .map(|agent| (agent, StartSource::Project))
        .or(person.map(|agent| (agent, StartSource::Person)));
    match named {
        // It stays when it is not installed, so the start says what to install.
        Some((agent, from)) if runs(facts, agent, elsewhere) => Ok((agent, from)),
        Some(_) => Ok((first_run(facts), StartSource::Policy)),
        None => Ok((first_run(facts), StartSource::Default)),
    }
}

/// Claude. When it is known to be missing, the first coding agent that is installed.
fn first_run(facts: &StartFacts) -> SessionAgent {
    let missing = facts
        .agent(SessionAgent::Claude)
        .is_some_and(|claude| !claude.installed);
    let others = SessionAgent::ALL
        .into_iter()
        .filter(|agent| *agent != SessionAgent::Nexus);
    let installed = others.filter(|agent| facts.installed(*agent) && agent.supported_on_current_platform());
    Some(installed)
        .filter(|_| missing)
        .and_then(|mut installed| installed.next())
        .unwrap_or(SessionAgent::Claude)
}

fn mode(intent: &StartIntent, facts: &StartFacts, agent: SessionAgent) -> Result<StartText, ErrorObject> {
    let offered = harness(agent).offered_modes();
    if let Some(asked) = &intent.mode {
        return PermissionMode::parse(asked)
            .filter(|mode| offered.contains(mode))
            .map(|mode| text(Some(mode.as_str()), StartSource::Asked))
            .ok_or_else(|| refused("mode", format!("{} has no mode {asked}.", crate::driver::label(agent))));
    }
    // An agent with fewer modes keeps a pick of its own; the others share one.
    let saved = match EVERY_MODE.iter().all(|mode| offered.contains(mode)) {
        true => facts.pick(&["mode"]),
        false => facts.pick(&["agentModes", agent.as_str()]),
    };
    let project = facts.project.defaults.mode.map(|mode| (mode, StartSource::Project));
    let person = || Some((saved.and_then(PermissionMode::parse)?, StartSource::Person));
    let (mode, from) = project
        .or_else(person)
        .filter(|(mode, _)| offered.contains(mode))
        .unwrap_or((harness(agent).default_mode(), StartSource::Default));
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
