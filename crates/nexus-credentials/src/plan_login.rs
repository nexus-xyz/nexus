//! A ChatGPT login that its person connected to Nexus once. Nexus keeps it sealed for that person.
//! A cloud machine that runs the person's session asks for it at each start of the agent, with the machine key.
//! The host holds it in memory, and only the maker's own agent gets it.

use super::*;

/// Codex's access token. The host passes it on Codex's own input. Nexus keeps the refresh token.
pub(super) struct Openai;

impl CredentialKind for Openai {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[(Holder::Host, Delivery::Memory), (Holder::Agent, Delivery::Memory)]
    }

    fn custody(&self) -> Custody {
        Custody::Nexus
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::SetBy("OpenAI")
    }

    fn terms(&self) -> Option<&'static str> {
        Some("https://openai.com/policies/row-terms-of-use/")
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        None
    }
}
