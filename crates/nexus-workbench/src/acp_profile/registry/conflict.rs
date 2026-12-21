use super::{Profile, policy};
use crate::{driver, event::SessionAgent};
use std::{fmt, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileConflict {
    Command(String),
    Name(String),
}

impl fmt::Display for ProfileConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Command(name) => write!(f, "Already saved as '{name}'. Use it, or revoke it first."),
            Self::Name(name) => write!(
                f,
                "The name '{name}' is taken. Choose a distinct name, such as '{name} (2)'."
            ),
        }
    }
}

pub(in crate::acp_profile) fn find<'a>(
    candidate: &Profile,
    resolved: Option<&Path>,
    saved: impl IntoIterator<Item = &'a Profile>,
) -> Option<ProfileConflict> {
    let name = candidate.name().trim();
    let mut name_taken = SessionAgent::ALL
        .into_iter()
        .any(|agent| unicase::eq(driver::label(agent), name));
    for profile in saved {
        if candidate.args() == profile.args()
            && let Some(resolved) = resolved
            && policy::resolve(profile.command()).is_ok_and(|path| path == resolved)
        {
            return Some(ProfileConflict::Command(profile.name().to_owned()));
        }
        name_taken |= unicase::eq(profile.name().trim(), name);
    }
    name_taken.then(|| ProfileConflict::Name(name.to_owned()))
}
