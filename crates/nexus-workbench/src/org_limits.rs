//! What the organization's managed policy lets agents do on this computer.
//!
//! The app that owns the store reads the policy and hands it over ([`crate::Host::org_limits`]). The workbench then
//! treats the organization as an ancestor of every session: `mode_ceiling` (`linked.rs`) takes the lower of the two, so
//! a root session, a subsession, a resumed one and a scheduled one all meet the limit at the checks they already had.
//!
//! A person who asks for a higher mode is refused, with the reason. A session nobody is there to ask about (a schedule,
//! a bot run) and one saved in a higher mode run in the highest mode their agent offers within the limit.
//!
//! An agent the organization does not allow starts nowhere: there is no lower choice to fall back to, so a saved session
//! of one is refused too, and its history stays.

use std::path::Path;

use crate::connection_view::mode_label;
use crate::driver;
use crate::event::{PermissionMode, SessionAgent};
use crate::linked::SubsessionAgents;
use nexus_client::config::managed_config_path;

/// The key, as configuration profiles and Group Policy name it. The managed JSON file writes it `maxPermissionMode`.
pub const MAX_PERMISSION_MODE: &str = "MaxPermissionMode";
/// The key, as [`MAX_PERMISSION_MODE`]: agent ids with commas between them. The managed JSON file writes it
/// `allowedAgents`, as a list.
pub const ALLOWED_AGENTS: &str = "AllowedAgents";

/// The agents an organization allows. A person's own ACP agents are one entry, `acp`: the policy cannot name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllowedAgents {
    built_in: SubsessionAgents,
    custom: bool,
}

impl AllowedAgents {
    pub const NONE: AllowedAgents = AllowedAgents {
        built_in: SubsessionAgents::NONE,
        custom: false,
    };

    /// The agents `ids` name, and the ids that name none.
    fn from_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> (AllowedAgents, Vec<String>) {
        let mut allowed = AllowedAgents::NONE;
        let mut unknown = Vec::new();
        for id in ids.into_iter().map(str::trim).filter(|id| !id.is_empty()) {
            if id == SessionAgent::Acp.as_str() {
                allowed.custom = true;
            } else if let Some(agent) = SessionAgent::parse(id) {
                allowed.built_in = allowed.built_in.with(agent, true);
            } else {
                unknown.push(id.to_string());
            }
        }
        (allowed, unknown)
    }

    pub fn allows(self, agent: SessionAgent) -> bool {
        if agent == SessionAgent::Acp {
            self.custom
        } else {
            self.built_in.allows(agent)
        }
    }

    fn and(self, other: AllowedAgents) -> AllowedAgents {
        AllowedAgents {
            built_in: self.built_in.and(other.built_in),
            custom: self.custom && other.custom,
        }
    }

    /// The agents allowed, in the order the app lists them.
    pub fn agents(self) -> impl Iterator<Item = SessionAgent> {
        SessionAgent::ALL
            .into_iter()
            .chain([SessionAgent::Acp])
            .filter(move |agent| self.allows(*agent))
    }
}

/// As the policy writes it: the ids.
impl serde::Serialize for AllowedAgents {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.agents().map(SessionAgent::as_str))
    }
}

/// One place that sets limits, for a person or an administrator who asks where a limit comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitSource {
    /// The file's path, or the operating system's policy by name.
    pub place: String,
    pub limits: OrgLimits,
    /// What could not be read there, one line each.
    pub errors: Vec<String>,
}

/// The limits in effect. The default has none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OrgLimits {
    /// The highest permission mode, by [`PermissionMode::rank`]. None: no limit.
    pub max_mode: Option<PermissionMode>,
    /// The agents that may run. None: every agent.
    pub agents: Option<AllowedAgents>,
}

impl OrgLimits {
    /// What a policy that cannot be read means: the administrator set something, so the least is allowed.
    pub const STRICTEST: OrgLimits = OrgLimits {
        max_mode: Some(PermissionMode::Plan),
        agents: Some(AllowedAgents::NONE),
    };

    /// The limit a managed `MaxPermissionMode` sets, by the mode's id ([`PermissionMode::parse`]). Text that names no
    /// mode is an error, for the caller to apply as Plan only.
    pub fn from_mode(text: &str) -> Result<OrgLimits, String> {
        let mode = PermissionMode::parse(text.trim()).ok_or_else(|| {
            format!(
                "{MAX_PERMISSION_MODE}: \u{201c}{}\u{201d} is not a permission mode, so sessions run in Plan only",
                text.trim()
            )
        })?;
        Ok(OrgLimits {
            max_mode: Some(mode),
            agents: None,
        })
    }

    /// The limit `ids` sets, and what it names that is no agent. Such an id allows nothing, so a policy that names none
    /// allows none.
    pub fn from_agents<'a>(ids: impl IntoIterator<Item = &'a str>) -> (OrgLimits, Option<String>) {
        let (agents, unknown) = AllowedAgents::from_ids(ids);
        let error = if agents == AllowedAgents::NONE {
            Some(format!(
                "{ALLOWED_AGENTS} names no agent Nexus runs, so no session starts"
            ))
        } else {
            (!unknown.is_empty()).then(|| format!("{ALLOWED_AGENTS}: Nexus runs no agent {}", unknown.join(", ")))
        };
        let limits = OrgLimits {
            max_mode: None,
            agents: Some(agents),
        };
        (limits, error)
    }

    /// The limits in a managed JSON file, and what could not be read in it.
    fn from_json(file: &serde_json::Value) -> (OrgLimits, Vec<String>) {
        use serde_json::Value;
        let set = |key: &str| file.get(key).filter(|value| !value.is_null());
        let mut errors = Vec::new();
        let mut limits = OrgLimits::default();
        if let Some(value) = set("maxPermissionMode") {
            match OrgLimits::from_mode(value.as_str().unwrap_or(&value.to_string())) {
                Ok(mode) => limits = limits.and(mode),
                Err(why) => {
                    limits.max_mode = OrgLimits::STRICTEST.max_mode;
                    errors.push(why);
                }
            }
        }
        if let Some(value) = set("allowedAgents") {
            let ids = value.as_array().map(Vec::as_slice).unwrap_or_default();
            let (agents, error) = OrgLimits::from_agents(ids.iter().filter_map(Value::as_str));
            limits = limits.and(agents);
            errors.extend(error);
        }
        (limits, errors)
    }

    /// The limits in the managed JSON file at `path` (`maxPermissionMode`, `allowedAgents`), and what could not be read
    /// in it. No file is no limit. A file that is there and cannot be read may hold one, so it counts as the strictest.
    pub fn from_managed_file(path: &Path) -> (OrgLimits, Vec<String>) {
        let strictest = |why: String| {
            let why = format!("{}: {why}, so no session starts", path.display());
            (OrgLimits::STRICTEST, vec![why])
        };
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Default::default(),
            Err(error) => {
                return strictest(error.to_string());
            }
        };
        let file: serde_json::Value = match serde_json::from_str(&text) {
            Ok(file) => file,
            Err(error) => {
                return strictest(format!("not valid JSON ({error})"));
            }
        };
        let (limits, errors) = OrgLimits::from_json(&file);
        let named = |why| format!("{}: {why}", path.display());
        (limits, errors.into_iter().map(named).collect())
    }

    /// The limits in this computer's managed JSON files, together ([`Self::managed_files`]).
    pub fn from_managed_files() -> (OrgLimits, Vec<String>) {
        OrgLimits::together(OrgLimits::managed_files())
    }

    /// The limits that hold when every one of `sources` applies, and all that could not be read.
    pub fn together(sources: impl IntoIterator<Item = LimitSource>) -> (OrgLimits, Vec<String>) {
        sources.into_iter().fold(
            Default::default(),
            |(limits, mut errors): (OrgLimits, Vec<String>), source| {
                errors.extend(source.errors);
                (limits.and(source.limits), errors)
            },
        )
    }

    /// This computer's managed JSON files that set a limit, or that could not be read. `NEXUS_MANAGED_CONFIG` names
    /// another file than the machine's own, and anyone can set a variable: it can add a limit, never lift the machine's.
    pub fn managed_files() -> Vec<LimitSource> {
        let env = |name: &str| std::env::var(name).ok();
        let machine = managed_config_path(&|name| env(name).filter(|_| name != "NEXUS_MANAGED_CONFIG"));
        let named = managed_config_path(&env);
        let mut paths = vec![machine];
        if !paths.contains(&named) {
            paths.push(named);
        }
        let read = |path: std::path::PathBuf| {
            let (limits, errors) = OrgLimits::from_managed_file(&path);
            LimitSource {
                place: path.display().to_string(),
                limits,
                errors,
            }
        };
        let sets = |source: &LimitSource| source.limits != OrgLimits::default() || !source.errors.is_empty();
        paths.into_iter().map(read).filter(sets).collect()
    }

    /// The limits that hold when both apply.
    pub fn and(self, other: OrgLimits) -> OrgLimits {
        OrgLimits {
            max_mode: match (self.max_mode, other.max_mode) {
                (Some(one), Some(two)) => Some(one.lower(two)),
                (one, two) => one.or(two),
            },
            agents: match (self.agents, other.agents) {
                (Some(one), Some(two)) => Some(one.and(two)),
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

    /// Why `agent` may not run at all: the organization does not allow it, or limits modes and the agent asks by its own
    /// settings, which Nexus can neither read nor lower. None when it may.
    pub fn agent_refusal(&self, agent: SessionAgent) -> Option<String> {
        if let Some(allowed) = self.agents.filter(|allowed| !allowed.allows(agent)) {
            let others: Vec<&str> = allowed.agents().map(driver::label).collect();
            return Some(if others.is_empty() {
                "Your organization's policy allows no agents on this computer.".into()
            } else {
                format!(
                    "Your organization doesn't allow {} on this computer. It allows: {}.",
                    driver::label(agent),
                    others.join(", ")
                )
            });
        }
        self.max_mode.filter(|max| *max != PermissionMode::BypassPermissions)?;
        (agent == SessionAgent::Acp || agent.permission_settings().is_some()).then(|| {
            format!(
                "Your organization limits permission modes on this computer. {} uses its own permission settings, so \
                 Nexus can't hold it to that limit.",
                driver::label(agent)
            )
        })
    }

    /// The mode a session of `agent` saved in `saved` starts in, or why it may not start. Every built-in agent's process
    /// starts after this check (`Workbench::clamp_to_ceiling`). `ancestors`: the modes in force above a subsession; None
    /// for a session a person started.
    pub(crate) fn start_mode(
        &self,
        agent: SessionAgent,
        saved: PermissionMode,
        ancestors: Option<&[PermissionMode]>,
    ) -> Result<PermissionMode, String> {
        if let Some(refusal) = self.agent_refusal(agent) {
            return Err(refusal);
        }
        if ancestors.is_none() && self.max_mode.is_none() {
            return Ok(saved);
        }
        let above = ancestors.unwrap_or_default().iter().copied();
        let mode = above.chain(self.max_mode).fold(saved, PermissionMode::lower);
        // A mode the agent does not offer would run in its own default, which may be looser: the highest one it offers
        // below, or no run at all.
        match crate::linked::mode_refusal(agent, mode, mode) {
            None => Ok(mode),
            Some(refusal) => driver::modes_within(agent, mode).last().copied().ok_or(refusal),
        }
    }

    /// The modes `agent` offers within the limit, lowest first.
    pub fn offered(&self, agent: SessionAgent) -> Vec<PermissionMode> {
        driver::modes_within(agent, self.max_mode.unwrap_or(PermissionMode::BypassPermissions))
    }

    /// The mode a session nobody asks about starts in: `mode`, or the highest one `agent` offers within the limit.
    pub fn lowered(&self, agent: SessionAgent, mode: PermissionMode) -> Result<PermissionMode, String> {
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

#[cfg(test)]
#[path = "org_limits_model_tests.rs"]
mod model_tests;
