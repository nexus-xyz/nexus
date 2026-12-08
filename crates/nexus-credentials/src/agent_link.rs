//! `nexus mcp` uses the machine key to mint a session link with `connectors.use`.
//! The link uses the session's runner lease. Connector writes require the person's setting and the organization's policy.
//! The client deletes the link at session end. Gateway can also expire a link after 30 idle minutes.

use super::*;

pub const MAX_HOURS: u64 = 12;

pub(super) struct AgentLink;

impl CredentialKind for AgentLink {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[(Holder::Agent, Delivery::Memory)]
    }

    fn custody(&self) -> Custody {
        Custody::Minted
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::AtMost(Duration::from_secs(MAX_HOURS * 3600))
    }

    fn terms(&self) -> Option<&'static str> {
        None
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        None
    }
}
