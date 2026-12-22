//! Who pays for a start: the organization through Gateway, the agent's own plan, or a provider saved on this computer.

use nexus_client::agents::Route;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::start::{Choice, StartSource};
use serde_json::Value;

use super::facts::{SavedProvider, StartFacts};
use super::refused;
use crate::cloud_agent::cloud_agent;
use crate::event::{SessionAgent, Via};
use crate::harness::harness;
use crate::provider::InstanceId;

/// The payer of a start, and where it came from.
#[derive(Debug, Clone)]
pub(super) struct Payer<'a> {
    pub via: Via,
    pub saved: Option<&'a SavedProvider>,
    pub from: StartSource,
}

impl Payer<'_> {
    pub fn id(&self, agent: SessionAgent) -> InstanceId {
        match self.saved {
            Some(saved) => saved.id.clone(),
            None => route_id(self.via, agent),
        }
    }
}

/// A route by its provider id. The plan is always named, so a start sent back as an intent keeps who pays.
fn route_id(via: Via, agent: SessionAgent) -> InstanceId {
    match (via, agent.coding()) {
        (Via::Subscription, Some(coding)) => InstanceId::subscription_own(coding),
        _ => InstanceId::nexus(),
    }
}

/// Whether `agent` runs on its own plan only: Gateway has no route for it.
fn plan_only(agent: SessionAgent) -> bool {
    agent
        .coding()
        .is_some_and(|coding| coding.entry().billing.gateway.is_none())
        && cloud_agent(agent).refused(Via::Nexus).is_some()
}

/// The routes a start of `agent` may take.
fn routes(facts: &StartFacts, agent: SessionAgent, on_cloud: bool) -> Vec<Via> {
    let runs = |via: &Via| !on_cloud || cloud_agent(agent).refused(*via).is_none();
    let gateway = !facts.signed_out && !plan_only(agent);
    let plan = agent.coding().is_some()
        && if facts.signed_out {
            harness(agent).offers_local_plan()
        } else {
            facts.plans_allowed
        };
    [(gateway, Via::Nexus), (plan, Via::Subscription)]
        .into_iter()
        .filter_map(|(open, via)| open.then_some(via))
        .filter(runs)
        .collect()
}

fn saved(facts: &StartFacts, agent: SessionAgent, on_cloud: bool) -> impl Iterator<Item = &SavedProvider> {
    let open = facts.signed_out && !on_cloud;
    facts
        .providers
        .iter()
        .filter(move |provider| open && provider.agents.contains(&agent))
}

pub(super) fn choices(facts: &StartFacts, agent: SessionAgent, on_cloud: bool) -> Vec<Choice> {
    let routes = routes(facts, agent, on_cloud).into_iter().map(|via| Choice {
        value: route_id(via, agent).as_str().into(),
        name: match (via, agent.coding()) {
            (Via::Subscription, Some(coding)) => format!("Your {} plan", coding.entry().identity.plan),
            _ => "Nexus".into(),
        },
    });
    let saved = saved(facts, agent, on_cloud).map(|provider| Choice {
        value: provider.id.as_str().into(),
        name: provider.name.clone(),
    });
    routes.chain(saved).collect()
}

pub(super) fn resolve<'a>(
    facts: &'a StartFacts,
    asked: Option<&str>,
    agent: SessionAgent,
    any_agent: bool,
    on_cloud: bool,
) -> Result<Payer<'a>, ErrorObject> {
    let routes = routes(facts, agent, on_cloud);
    if let Some(asked) = asked {
        let route = routes.iter().find(|via| route_id(**via, agent).as_str() == asked);
        let saved = saved(facts, agent, on_cloud).find(|provider| provider.id.as_str() == asked);
        let via = match (route, saved) {
            (Some(via), _) => *via,
            (None, Some(_)) => Via::Nexus,
            (None, None) => return Err(refused("provider", format!("{asked} cannot pay for this session."))),
        };
        let from = StartSource::Asked;
        return Ok(Payer { via, saved, from });
    }
    let (via, from) = unasked(facts, agent, any_agent, on_cloud);
    // A plan pick with plans off, or on a machine that takes no plan, runs on the route that is left.
    let (via, from) = match routes.first() {
        Some(first) if !routes.contains(&via) => (*first, StartSource::Policy),
        _ => (via, from),
    };
    Ok(Payer { via, saved: None, from })
}

fn unasked(facts: &StartFacts, agent: SessionAgent, any_agent: bool, on_cloud: bool) -> (Via, StartSource) {
    use StartSource::{Default, Person};
    if facts.signed_out || plan_only(agent) {
        return (Via::Subscription, Default);
    }
    if agent == SessionAgent::Nexus {
        return (Via::Nexus, Default);
    }
    let picked = facts.pick(&["via", agent.as_str()]).and_then(Via::parse);
    // The agent signs in on the machine itself, so its plan is the default only when the person has one.
    if on_cloud && picked.is_none() && cloud_agent(agent).device_sign_in() {
        let has_plan = facts.plans_allowed && facts.signed_in.contains(&agent);
        return (if has_plan { Via::Subscription } else { Via::Nexus }, Default);
    }
    if any_agent {
        return (
            if facts.plans_allowed {
                Via::Subscription
            } else {
                Via::Nexus
            },
            Person,
        );
    }
    match picked {
        Some(via) => (via, Person),
        None => gateways_route(facts, agent),
    }
}

/// The route when the person picked none: the one Gateway keeps for them; else the plan when Gateway's own route
/// cannot run and the plan can; else Gateway's default.
fn gateways_route(facts: &StartFacts, agent: SessionAgent) -> (Via, StartSource) {
    let answer = facts.access.as_ref().filter(|_| facts.plans_allowed);
    let (Some(answer), Some(coding)) = (answer, agent.coding()) else {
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
