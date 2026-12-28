//! Which plan account pays for a start. One that the caller names is used or refused, never replaced.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::start::{StartIntent, StartSource, StartText};

use super::facts::StartFacts;
use super::payer::{Payer, route_id};
use super::{refused, text};
use crate::driver::label;
use crate::event::{SessionAgent, Via};

const PARAM: &str = "planAccount";

/// Checks what the intent says beside the account that it names, before the payer is known.
pub(super) fn check(
    intent: &StartIntent,
    facts: &StartFacts,
    agent: SessionAgent,
    elsewhere: bool,
) -> Result<(), ErrorObject> {
    if intent.plan_account.is_none() {
        return Ok(());
    }
    let name = label(agent);
    let why = if intent.agent.is_none() {
        "Name the agent that the account belongs to.".to_owned()
    } else if elsewhere {
        "An account of this computer cannot pay for a session on a cloud machine.".to_owned()
    } else if agent.coding().is_none() {
        format!("{name} has no plan accounts.")
    } else if intent.provider.as_deref().is_some_and(|payer| payer != plan(agent)) {
        format!("An account pays only for a session on the {name} plan.")
    } else if !facts.signed_out && !facts.plans_allowed && !facts.plans_unheard {
        "Your organization does not let sessions run on a person's own plan.".to_owned()
    } else {
        return Ok(());
    };
    Err(refused(PARAM, why))
}

/// The provider that the agent's own plan is.
fn plan(agent: SessionAgent) -> String {
    route_id(Via::Subscription, agent).as_str().to_owned()
}

/// The payer that the intent asks for: an account that it names pays through its plan.
pub(super) fn payer(intent: &StartIntent, agent: SessionAgent) -> Option<String> {
    match intent.plan_account {
        Some(_) => Some(plan(agent)),
        None => intent.provider.clone(),
    }
}

/// The account of the start that `payer` pays for.
pub(super) fn resolve(
    intent: &StartIntent,
    facts: &StartFacts,
    agent: SessionAgent,
    payer: &Payer,
    elsewhere: bool,
) -> Result<StartText, ErrorObject> {
    let of = |agent| facts.accounts.iter().filter(move |account| account.agent == agent);
    if let Some(asked) = &intent.plan_account {
        let name = label(agent);
        let why = match of(agent).find(|account| account.id == *asked) {
            Some(account) if !account.signed_out => return Ok(text(Some(asked), StartSource::Asked)),
            Some(_) => format!("That {name} account is signed out. Sign it in again, then start the session."),
            None => match facts.accounts.iter().find(|account| account.id == *asked) {
                Some(other) => format!("That account belongs to {}, not to {name}.", label(other.agent)),
                None => format!("That {name} account is not on this computer."),
            },
        };
        return Err(refused(PARAM, why));
    }
    let on_plan = payer.via == Via::Subscription && payer.saved.is_none() && !elsewhere;
    let id = of(agent)
        .find(|account| on_plan && account.starts)
        .map(|account| account.id.as_str());
    let from = match id {
        None | Some("") => StartSource::Default,
        Some(_) => StartSource::Person,
    };
    Ok(text(id, from))
}
