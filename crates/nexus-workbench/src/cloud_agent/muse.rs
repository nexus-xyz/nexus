use nexus_agents::Muse;
use nexus_credentials::Kind;

use super::{Check, CloudAgent, FirstRun, InstructionsFile};
use crate::event::Via;

impl CloudAgent for Muse {
    fn checks(&self) -> &'static [Check] {
        &[]
    }

    fn refused(&self, _via: Via) -> Option<&'static str> {
        Some("Muse Code runs on this computer only.")
    }

    fn instructions(&self) -> Option<InstructionsFile> {
        None
    }

    fn plan_sign_in(&self) -> Option<Kind> {
        None
    }

    fn device_sign_in(&self) -> bool {
        false
    }

    fn first_run(&self) -> Option<FirstRun> {
        None
    }
}
