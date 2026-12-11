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
        match FundingPolicy::parse(provider.get("funding_policy")) {
            FundingPolicy::Missing | FundingPolicy::Unknown | FundingPolicy::OwnKeyOrNexus => Self::Legacy,
            FundingPolicy::KeyOnly(scope) => match CallerKey::parse(provider.get("caller_key")) {
                CallerKey::Usable => Self::Usable,
                CallerKey::Unusable(problem) => Self::Required(KeyRequirement { scope, problem }),
            },
        }
    }

    pub fn requirement(self) -> Option<KeyRequirement> {
        match self {
            Self::Required(requirement) => Some(requirement),
            Self::Legacy | Self::Usable => None,
        }
    }
}

impl KeyRequirement {
    pub fn label(self, provider: &str) -> String {
        format!("{provider} key required")
    }

    pub fn reason(self) -> String {
        let scope = match self.scope {
            KeyScope::Scoped => "This provider needs a personal, team, or organization key.",
            KeyScope::Organization => "This provider needs an organization key.",
        };
        let problem = match self.problem {
            KeyProblem::NoKey => return scope.into(),
            KeyProblem::Rejected => "The provider rejected the key.",
            KeyProblem::InvalidTeam => "The selected team could not be verified.",
            KeyProblem::LookupFailed => "Gateway could not check the key.",
            KeyProblem::Unknown => "The key status is unavailable.",
        };
        format!("{scope} {problem}")
    }
}

#[cfg(test)]
#[path = "key_access_tests.rs"]
mod tests;
