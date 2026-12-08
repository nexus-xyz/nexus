//! These grants authorize the run's local orchestration, app tools, plugin launcher, and browser connections.
//! Each grant works on the device that runs its server.

use super::*;

pub const ORCHESTRA_ENV: &str = "NEXUS_APP_MCP_TOKEN";
pub const APP_ENV: &str = "NEXUS_MCP_APP_TOKEN";
pub const LAUNCH_ENV: &str = "NEXUS_MCP_LAUNCH_TOKEN";
pub const BROWSER_ENV: &str = "NEXUS_BROWSER_TOKEN";

pub(super) struct LoopbackGrant;

impl CredentialKind for LoopbackGrant {
    fn deliveries(&self) -> &'static [(Holder, Delivery)] {
        &[
            (Holder::Agent, Delivery::Env(ORCHESTRA_ENV)),
            (Holder::Agent, Delivery::Env(APP_ENV)),
            (Holder::Agent, Delivery::Env(LAUNCH_ENV)),
            (Holder::Agent, Delivery::Env(BROWSER_ENV)),
        ]
    }

    fn custody(&self) -> Custody {
        Custody::Minted
    }

    fn lifetime(&self) -> Lifetime {
        Lifetime::OneRun
    }

    fn terms(&self) -> Option<&'static str> {
        None
    }

    fn shape(&self) -> Option<fn(&str) -> bool> {
        None
    }
}
