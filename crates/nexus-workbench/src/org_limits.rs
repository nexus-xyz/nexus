//! What the organization's managed policy lets agents do on this computer.
//!
//! The app that owns the store reads the policy and hands it over ([`crate::Host::org_limits`]). The workbench then
//! treats the organization as an ancestor of every session: `mode_ceiling` (`linked.rs`) takes the lower of the two, so
//! a root session, a subsession, a resumed one and a scheduled one all meet the limit at the checks they already had.
//!
//! A person who asks for a higher mode is refused, with the reason. A session nobody is there to ask about (a schedule,
//! a bot run) and one saved in a higher mode run in the highest mode their agent offers within the limit.

use std::path::Path;

use crate::connection_view::mode_label;
use crate::driver;
use crate::event::{PermissionMode, SessionAgent};
use nexus_client::config::managed_config_path;

/// The key, as configuration profiles and Group Policy name it. The managed JSON file writes it `maxPermissionMode`.
pub const MAX_PERMISSION_MODE: &str = "MaxPermissionMode";

/// The limits in effect. The default has none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OrgLimits {
    /// The highest permission mode, by [`PermissionMode::rank`]. None: no limit.
    pub max_mode: Option<PermissionMode>,
}

impl OrgLimits {
    /// What a policy that cannot be read means: the administrator set something, so the least is allowed.
    pub const STRICTEST: OrgLimits = OrgLimits {
        max_mode: Some(PermissionMode::Plan),
    };

    /// The limit a managed `MaxPermissionMode` sets, by the mode's id ([`PermissionMode::parse`]). Text that names no
    /// mode is an error, for the caller to apply as [`Self::STRICTEST`].
    pub fn from_mode(text: &str) -> Result<OrgLimits, String> {
        let mode = PermissionMode::parse(text.trim()).ok_or_else(|| {
            format!(
                "{MAX_PERMISSION_MODE}: \u{201c}{}\u{201d} is not a permission mode, so sessions run in Plan only",
                text.trim()
            )
        })?;
        Ok(OrgLimits { max_mode: Some(mode) })
    }

    /// The limits in the managed JSON file at `path` (`maxPermissionMode`), and what could not be read in it. No file
    /// is no limit. A file that is there and cannot be read may hold one, so it counts as the strictest.
    pub fn from_managed_file(path: &Path) -> (OrgLimits, Option<String>) {
        let strictest = |why: String| (OrgLimits::STRICTEST, Some(why));
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Default::default(),
            Err(error) => {
                return strictest(format!("{}: {error}, so sessions run in Plan only", path.display()));
            }
        };
        let file: serde_json::Value = match serde_json::from_str(&text) {
            Ok(file) => file,
            Err(error) => {
                return strictest(format!(
                    "{}: not valid JSON ({error}), so sessions run in Plan only",
                    path.display()
                ));
            }
        };
        match file.get("maxPermissionMode") {
            None | Some(serde_json::Value::Null) => Default::default(),
            Some(value) => match OrgLimits::from_mode(value.as_str().unwrap_or(&value.to_string())) {
                Ok(limits) => (limits, None),
                Err(why) => strictest(format!("{}: {why}", path.display())),
            },
        }
    }

    /// The limits in this computer's managed JSON files. `NEXUS_MANAGED_CONFIG` names another file than the machine's
    /// own, and anyone can set a variable: it can add a limit, never lift the machine's.
    pub fn from_managed_files() -> (OrgLimits, Vec<String>) {
        let env = |name: &str| std::env::var(name).ok();
        let machine = managed_config_path(&|name| env(name).filter(|_| name != "NEXUS_MANAGED_CONFIG"));
        let named = managed_config_path(&env);
        let (mut limits, error) = OrgLimits::from_managed_file(&machine);
        let mut errors: Vec<String> = error.into_iter().collect();
        if named != machine {
            let (more, error) = OrgLimits::from_managed_file(&named);
            limits = limits.and(more);
            errors.extend(error);
        }
        (limits, errors)
    }

    /// The limits that hold when both apply.
    pub fn and(self, other: OrgLimits) -> OrgLimits {
        OrgLimits {
            max_mode: match (self.max_mode, other.max_mode) {
                (Some(one), Some(two)) => Some(one.lower(two)),
                (one, two) => one.or(two),
            },
        }
    }

    /// Why a session may not run in `mode`. None when it may.
    pub fn mode_refusal(&self, mode: PermissionMode) -> Option<String> {
        let max = self.max_mode.filter(|max| mode.rank() > max.rank())?;
        Some(format!(
            "Your organization allows up to {} on this computer, so a session can't run in {}.",
            mode_label(max),
            mode_label(mode)
        ))
    }

    /// Why `agent` may not run at all: it asks by its own settings, which Nexus can neither read nor lower. None when it
    /// may, or when the organization set no limit.
    pub fn agent_refusal(&self, agent: SessionAgent) -> Option<String> {
        self.max_mode.filter(|max| *max != PermissionMode::BypassPermissions)?;
        (agent == SessionAgent::Acp || agent.permission_settings().is_some()).then(|| {
            format!(
                "Your organization limits permission modes on this computer. {} uses its own permission settings, so \
                 Nexus can't hold it to that limit.",
                driver::label(agent)
            )
        })
    }

    /// The mode a session nobody asks about starts in: `mode`, or the highest one `agent` offers within the limit.
    pub(crate) fn lowered(&self, agent: SessionAgent, mode: PermissionMode) -> Result<PermissionMode, String> {
        let Some(max) = self.max_mode.filter(|max| mode.rank() > max.rank()) else {
            return Ok(mode);
        };
        driver::modes_within(agent, max).last().copied().ok_or_else(|| {
            format!(
                "Your organization allows up to {} on this computer, and {} has no permission mode at or below it.",
                mode_label(max),
                driver::label(agent)
            )
        })
    }
}

#[cfg(test)]
#[path = "org_limits_tests.rs"]
mod tests;
