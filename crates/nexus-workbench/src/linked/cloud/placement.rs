//! Where `start_session` runs a subsession: `location` (`auto`, `cloud`, `local`) and `device`. `auto` follows the
//! parent's project's Runs on default ([`crate::project_defaults::RunsOn`]); with none, this computer.

use serde::{Deserialize, Serialize};

use super::ChildTransport;
use crate::Workbench;
use crate::linked::{OrchCode, OrchError, refuse};
use crate::project_defaults::RunsOn;

/// `start_session`'s `location`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Location {
    /// The project's Runs on default.
    #[default]
    Auto,
    Cloud,
    Local,
}

impl Location {
    pub fn parse(value: &str) -> Option<Location> {
        match value {
            "auto" => Some(Location::Auto),
            "cloud" => Some(Location::Cloud),
            "local" => Some(Location::Local),
            _ => None,
        }
    }
}

/// Where a start asked to run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Placement {
    pub location: Location,
    /// A computer by its name or id.
    pub device: Option<String>,
}

/// Why a device other than this computer is refused.
pub(crate) const OTHER_DEVICE: &str = "Only this computer runs a local subsession for now. Leave device out, or name \
                                        this computer.";

/// The transport for `location`, with `runs_on` the project's default.
pub fn transport(location: Location, runs_on: Option<RunsOn>) -> ChildTransport {
    match (location, runs_on) {
        (Location::Cloud, _) | (Location::Auto, Some(RunsOn::Cloud)) => ChildTransport::Gateway,
        (Location::Local, _) | (Location::Auto, Some(RunsOn::Local) | None) => ChildTransport::Local,
    }
}

impl Workbench {
    /// The transport for a start of `parent_id`'s child placed at `placement`. A device with a cloud location, or a
    /// device that is not this computer, is refused (`bad_input`, `device_unavailable` from Gateway's words).
    pub(crate) fn place_child(&self, parent_id: &str, placement: &Placement) -> Result<ChildTransport, OrchError> {
        let parent = self
            .reader()
            .thread(parent_id)?
            .ok_or_else(|| OrchError::new(OrchCode::OrgMismatch, "That session is not in this organization."))?;
        let runs_on = self.project_defaults(&parent.summary.project_id)?.runs_on;
        let transport = transport(placement.location, runs_on);
        if let Some(device) = placement.device.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
            if transport == ChildTransport::Gateway {
                return refuse(
                    OrchCode::BadInput,
                    "device names a computer: leave it out for a cloud subsession.",
                );
            }
            if !self.is_this_computer(device)? {
                let mut error = OrchError::new(OrchCode::BadInput, OTHER_DEVICE);
                error.gateway_code = Some("device_unavailable".into());
                return Err(error);
            }
        }
        Ok(transport)
    }

    /// Whether `device` names this computer: its id, or its name in any case.
    fn is_this_computer(&self, device: &str) -> crate::Result<bool> {
        let (id, name) = self.store().computer_identity()?;
        Ok(device.eq_ignore_ascii_case(&name) || id.as_deref() == Some(device))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_follows_runs_on_and_the_others_win() {
        assert_eq!(transport(Location::Auto, None), ChildTransport::Local);
        assert_eq!(transport(Location::Auto, Some(RunsOn::Local)), ChildTransport::Local);
        assert_eq!(transport(Location::Auto, Some(RunsOn::Cloud)), ChildTransport::Gateway);
        assert_eq!(transport(Location::Cloud, Some(RunsOn::Local)), ChildTransport::Gateway);
        assert_eq!(transport(Location::Local, Some(RunsOn::Cloud)), ChildTransport::Local);
        assert_eq!(Location::parse("cloud"), Some(Location::Cloud));
        assert_eq!(Location::parse("moon"), None);
    }
}
