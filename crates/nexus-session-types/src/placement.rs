//! Where `start_session` runs a subsession (`nexus_workbench::linked::cloud::placement`).

use serde::{Deserialize, Serialize};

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
