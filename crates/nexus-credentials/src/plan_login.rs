//! A plan login that its person connected to Nexus once. Nexus keeps it sealed for that person.
//! A cloud machine that runs the person's session asks for it at each start of the agent, with the machine key.
//! The host holds it in memory, and only the maker's own agent gets it.

use super::*;

pub(super) struct Anthropic;

impl CredentialKind for Anthropic {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[
            (Holder::Host, Delivery::Memory),
            (Holder::Agent, Delivery::Env(plan_sign_in::ANTHROPIC_TOKEN_ENV)),
        ]
    }

    fn custody(&self) -> Custody {
        Custody::Nexus
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::SetBy("Anthropic")
    }

    fn terms(&self) -> Option<&'static str> {
        Some(plan_sign_in::ANTHROPIC_TERMS)
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        Some(plan_sign_in::looks_like_setup_token)
    }
}
