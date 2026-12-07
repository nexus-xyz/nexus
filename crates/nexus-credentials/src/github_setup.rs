//! The host exchanges a sealed grant and the machine key for a GitHub App token.
//! The token grants read access to one repository. The host keeps it in memory for the setup clone.

use super::*;

pub(super) struct GithubSetup;

impl CredentialKind for GithubSetup {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[(Holder::Host, Delivery::Memory), (Holder::Host, Delivery::GitHeader)]
    }

    fn custody(&self) -> Custody {
        Custody::Minted
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::AtMost(Duration::from_secs(3600))
    }

    fn terms(&self) -> Option<&'static str> {
        None
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        None
    }
}
