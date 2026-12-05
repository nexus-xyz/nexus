//! Cursor never runs on a cloud machine: it runs on this computer only.

use nexus_agents::Cursor;

use nexus_credentials::Kind;

use super::{Check, CloudAgent, FirstRun, InstructionsFile};
use crate::event::Via;

impl CloudAgent for Cursor {
    fn checks(&self) -> &'static [Check] {
        &[]
    }

    fn refused(&self, _via: Via) -> Option<&'static str> {
        Some("Cursor runs on this computer only.")
    }

    fn instructions(&self) -> Option<InstructionsFile> {
        None
    }

    fn plan_sign_in(&self) -> Option<Kind> {
        None
    }

    fn first_run(&self) -> Option<FirstRun> {
        None
    }
}
