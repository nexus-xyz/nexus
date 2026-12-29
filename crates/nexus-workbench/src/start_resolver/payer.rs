//! Who pays for a start: the organization through Gateway, the agent's own plan, or a provider saved on this computer.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::start::{Choice, StartSource};

use super::facts::{SavedProvider, StartFacts};
use super::refused;
use super::rules::{Paying, plan_only, usual_payer};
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
pub fn route_id(via: Via, agent: SessionAgent) -> InstanceId {
    match (via, agent.coding()) {
        (Via::Subscription, Some(coding)) => InstanceId::subscription_own(coding),
        _ => InstanceId::nexus(),
    }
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
        let plan = Via::Subscription;
        let unheard = facts.plans_unheard
            && !facts.signed_out
            && route_id(plan, agent).as_str() == asked
            && takes_plan(agent, on_cloud);
        let via = match (route, saved) {
            (Some(via), _) => *via,
            (None, None) if unheard => plan,
            (None, Some(_)) => Via::Nexus,
            (None, None) => return Err(refused("provider", format!("{asked} cannot pay for this session."))),
        };
        let from = StartSource::Asked;
        return Ok(Payer { via, saved, from });
    }
    let (via, from) = unasked(facts, agent, any_agent, on_cloud);
    // A plan pick with plans off, or on a machine that takes no plan, runs on the route that is left.
    // While nobody said if plans are off, the plan stays: the launch asks.
    let (via, from) = match routes.first() {
        _ if facts.plans_unheard && via == Via::Subscription && takes_plan(agent, on_cloud) => (via, from),
        Some(first) if !routes.contains(&via) => (*first, StartSource::Policy),
        _ => (via, from),
    };
    Ok(Payer { via, saved: None, from })
}

fn takes_plan(agent: SessionAgent, on_cloud: bool) -> bool {
    agent.coding().is_some() && (!on_cloud || cloud_agent(agent).refused(Via::Subscription).is_none())
}

fn unasked(facts: &StartFacts, agent: SessionAgent, any_agent: bool, on_cloud: bool) -> (Via, StartSource) {
    usual_payer(
        agent,
        &Paying {
            signed_out: facts.signed_out,
            plans_allowed: facts.plans_allowed,
            plans_unheard: facts.plans_unheard,
            access: facts.access.as_ref(),
            picked: facts.pick(&["via", agent.as_str()]).and_then(Via::parse),
            any_agent,
            on_cloud,
            has_plan: facts.signed_in.contains(&agent),
        },
    )
}
