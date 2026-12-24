//! What an agent's Nexus tools run on, and what a launch does when Gateway refuses to give them a key.
//!
//! The tools never run on the person's own sign-in, or a cloud machine's key, after a refusal. A coding agent starts
//! without the tools that need Nexus. Its own key must then be its session's: the sign-in does not reach it that way
//! either ([`without_sign_in`]).

use nexus_client::agent_routes::AgentKey;

use super::StartError;
use crate::driver::label;
use crate::event::{SessionAgent, Via};

/// What the tools of one launch run on. Its `Debug` names the kind only.
#[derive(Clone, PartialEq, Eq)]
pub enum ToolsKey {
    /// The tools key Gateway gave.
    Minted(String),
    /// The launch's own key: this Gateway does not have the route (404 or 405), or the launch did not ask.
    SignIn,
    /// Gateway refused a tools key. The tools that need Nexus are off for the session.
    Refused,
}

impl std::fmt::Debug for ToolsKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Minted(_) => "ToolsKey::Minted(..)",
            Self::SignIn => "ToolsKey::SignIn",
            Self::Refused => "ToolsKey::Refused",
        })
    }
}

impl ToolsKey {
    pub fn minted(&self) -> Option<&str> {
        match self {
            Self::Minted(key) => Some(key),
            Self::SignIn | Self::Refused => None,
        }
    }

    pub fn is_refused(&self) -> bool {
        *self == Self::Refused
    }

    /// The key the tools use, where `sign_in` is the launch's own. None: they get no key.
    pub fn key<'a>(&'a self, sign_in: &'a str) -> Option<&'a str> {
        match self {
            Self::Minted(key) => Some(key),
            Self::SignIn => Some(sign_in),
            Self::Refused => None,
        }
    }
}

/// The agent's own key after Gateway refused its tools key. On the person's plan, it runs without one and reports no
/// usage. A model through Nexus needs the session's key, so without it the start stops.
pub(super) fn without_sign_in(agent: SessionAgent, via: Via, key: AgentKey) -> Result<AgentKey, StartError> {
    match key {
        AgentKey::SignIn if via == Via::Subscription => Ok(AgentKey::None),
        AgentKey::SignIn => Err(refused(agent)),
        key => Ok(key),
    }
}

/// Why an agent that needs a Nexus key does not start.
pub(super) fn refused(agent: SessionAgent) -> StartError {
    StartError::Stopped(format!(
        "Nexus did not give this session a key, so {} can't start. Try again, or sign in to Nexus again.",
        label(agent)
    ))
}
