use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyScope {
    Scoped,
    Organization,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FundingPolicy {
    OwnKeyOrNexus,
    KeyOnly(KeyScope),
    Missing,
    Unknown,
}

impl FundingPolicy {
    fn parse(value: Option<&Value>) -> Self {
        match value.and_then(Value::as_str) {
            Some("own_key_or_nexus") => Self::OwnKeyOrNexus,
            Some("scoped_key_only") => Self::KeyOnly(KeyScope::Scoped),
            Some("organization_key_only") => Self::KeyOnly(KeyScope::Organization),
            None if value.is_none_or(Value::is_null) => Self::Missing,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyProblem {
    Rejected,
    Disabled,
    NoKey,
    InvalidTeam,
    LookupFailed,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CallerKey {
    Usable,
    Unusable(KeyProblem),
}

impl CallerKey {
    fn parse(value: Option<&Value>) -> Self {
        match value.and_then(Value::as_str) {
            Some("usable") => Self::Usable,
            Some("rejected") => Self::Unusable(KeyProblem::Rejected),
            Some("none") => Self::Unusable(KeyProblem::NoKey),
            Some("invalid_team") => Self::Unusable(KeyProblem::InvalidTeam),
            Some("lookup_failed") => Self::Unusable(KeyProblem::LookupFailed),
            _ => Self::Unusable(KeyProblem::Unknown),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAccess {
    Legacy,
    Unknown,
    Usable,
    Required(KeyRequirement),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyRequirement {
    scope: KeyScope,
    problem: KeyProblem,
}

impl KeyAccess {
    pub fn from_json(provider: &Value) -> Self {
        let scope = match FundingPolicy::parse(provider.get("funding_policy")) {
            FundingPolicy::Missing | FundingPolicy::OwnKeyOrNexus => return Self::Legacy,
            FundingPolicy::Unknown => return Self::Unknown,
            FundingPolicy::KeyOnly(scope) => scope,
        };
        let caller_key = provider.get("caller_key").filter(|value| !value.is_null());
        let enabled = provider.get("enabled").and_then(Value::as_bool);
        let has_org_key = caller_key.is_none()
            && scope == KeyScope::Organization
            && enabled == Some(true)
            && provider.get("byok").and_then(Value::as_bool) == Some(true)
            && provider.get("key").and_then(Value::as_str) == Some("valid");
        match CallerKey::parse(caller_key) {
            CallerKey::Usable if enabled != Some(false) => Self::Usable,
            CallerKey::Usable => Self::Required(KeyRequirement {
                scope,
                problem: KeyProblem::Disabled,
            }),
            CallerKey::Unusable(_) if has_org_key => Self::Usable,
            CallerKey::Unusable(problem) => Self::Required(KeyRequirement { scope, problem }),
        }
    }

    pub fn key_only(self) -> bool {
        match self {
            Self::Usable | Self::Required(_) => true,
            Self::Legacy | Self::Unknown => false,
        }
    }

    pub fn requirement(self) -> Option<KeyRequirement> {
        match self {
            Self::Required(requirement) => Some(requirement),
            Self::Legacy | Self::Unknown | Self::Usable => None,
        }
    }
}

impl KeyRequirement {
    pub fn label(self, provider: &str) -> String {
        match self.problem {
            KeyProblem::InvalidTeam => "Team unavailable".into(),
            KeyProblem::LookupFailed => format!("{provider} key status unknown"),
            KeyProblem::Rejected | KeyProblem::Disabled | KeyProblem::NoKey | KeyProblem::Unknown => {
                format!("{provider} key required")
            }
        }
    }

    pub fn reason(self, provider: &str, id: &str) -> String {
        let problem = match self.problem {
            KeyProblem::InvalidTeam => {
                return "You can't use this team. Choose another team or use your default team.".into();
            }
            KeyProblem::LookupFailed => return Self::lookup_failed(provider),
            KeyProblem::NoKey => "",
            KeyProblem::Rejected => "The provider rejected the key. ",
            KeyProblem::Disabled => "The provider is disabled. ",
            KeyProblem::Unknown => "The key status is unavailable. ",
        };
        let hint = match self.scope {
            KeyScope::Scoped => {
                format!(
                    "Run `nexus keys add {id} <key> --user me` for a personal key, or ask an admin for a team or organization key."
                )
            }
            KeyScope::Organization => "An owner or admin adds an organization key in Settings › Providers.".into(),
        };
        format!("{problem}{hint}")
    }

    pub fn send_note(self, provider: &str, id: &str) -> String {
        let message = self.reason(provider, id);
        match self.problem {
            KeyProblem::InvalidTeam | KeyProblem::LookupFailed => message,
            KeyProblem::Rejected | KeyProblem::Disabled | KeyProblem::NoKey | KeyProblem::Unknown => {
                format!("{}. {message}", self.label(provider))
            }
        }
    }

    pub fn lookup_failed(provider: &str) -> String {
        format!("Couldn't check your {provider} key. Try again.")
    }
}

#[cfg(test)]
#[path = "key_access_tests.rs"]
mod tests;
