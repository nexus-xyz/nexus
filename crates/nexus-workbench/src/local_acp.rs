//! Identities and admission for local custom sessions.

use crate::acp_profile::{ApprovedProfile, LocalScope, ProfileId, Profiles};
use crate::event::SessionAgent;
use crate::store::custom::HistoryScope;
use uuid::Uuid;

/// Static dispatch for the ACP adapter. Profile data belongs to a session.
pub struct Acp;

pub const LOCAL_ONLY: &str = "Custom ACP sessions require an approved local profile in Nexus Desktop.";
pub const UNAVAILABLE: &str = "Custom ACP sessions are unavailable in this build.";

/// Refuse custom identities before using any built-in launch services or storage.
pub fn require_builtin(agent: SessionAgent) -> Result<(), String> {
    if agent == SessionAgent::Acp {
        return Err(LOCAL_ONLY.into());
    }
    Ok(())
}

/// Refuse a local profile on a string-valued Gateway start boundary.
pub fn require_builtin_wire(agent: &str) -> crate::Result<()> {
    if agent == SessionAgent::Acp.as_str() || ProfileId::parse(agent).is_some() {
        return Err(LOCAL_ONLY.into());
    }
    Ok(())
}

/// A validated session identity. The native conversation ID is separate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionIdentity {
    Builtin(Builtin),
    Acp(ProfileId),
}

/// A built-in tag validated at the identity boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Builtin(SessionAgent);

impl SessionIdentity {
    pub fn new(agent: SessionAgent, profile: Option<ProfileId>) -> Result<Self, &'static str> {
        match (agent, profile) {
            (SessionAgent::Acp, Some(profile)) => Ok(Self::Acp(profile)),
            (SessionAgent::Acp, None) => Err("Supply the local ACP profile ID."),
            (agent, None) => Ok(Self::Builtin(Builtin(agent))),
            (_, Some(_)) => Err("Only a custom ACP session can name a local profile."),
        }
    }

    pub fn agent(self) -> SessionAgent {
        match self {
            Self::Builtin(Builtin(agent)) => agent,
            Self::Acp(_) => SessionAgent::Acp,
        }
    }
}

/// Request on the Desktop-only route. It carries no Gateway payer, account folder or provider.
pub struct LaunchRequest {
    profile: ProfileId,
}

impl LaunchRequest {
    pub fn new(identity: SessionIdentity) -> Result<Self, &'static str> {
        match identity {
            SessionIdentity::Acp(profile) => Ok(Self { profile }),
            SessionIdentity::Builtin(_) => Err("Choose a local ACP profile."),
        }
    }
}

/// The approval projected for one session. Refresh it from the registry at admission.
pub struct Start<'a> {
    pub(crate) profile: ApprovedProfile<'a>,
    pub(crate) scope: HistoryScope,
    pub(crate) native_id: Option<String>,
}

impl Start<'_> {
    pub fn identity(&self) -> SessionIdentity {
        SessionIdentity::Acp(self.profile.id())
    }

    pub fn harness(&self) -> &'static dyn crate::harness::Harness {
        crate::harness::harness(self.identity().agent())
    }

    pub fn name(&self) -> &str {
        self.profile.name()
    }

    pub fn native_id(&self) -> Option<&str> {
        self.native_id.as_deref()
    }

    pub fn check_protocol(&self) -> crate::Result<()> {
        Err(UNAVAILABLE.into())
    }
}

fn resolve<'a>(
    request: LaunchRequest,
    scope: HistoryScope,
    owner: LocalScope,
    profiles: &'a mut Profiles,
    previous: Option<(Uuid, String)>,
) -> crate::Result<Start<'a>> {
    let profile = profiles
        .resolve(request.profile, owner)
        .ok_or("Approve this local ACP profile before starting a session.")?;
    let native_id = match previous {
        Some((revision, id)) if profile.revision() == revision => Some(id),
        Some(_) => return Err("This session belongs to an earlier approval. Start a new session.".into()),
        None => None,
    };
    Ok(Start {
        profile,
        scope,
        native_id,
    })
}

mod history;
pub use history::{History, Run};

#[cfg(test)]
mod tests;
