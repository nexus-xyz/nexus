//! The card a session shows before its agent creates a linked session (`nexus_workbench::session_choice`).

use serde::{Deserialize, Serialize};

use crate::event::{PermissionMode, SessionAgent, Via};
use crate::placement::Location;

/// What the start card asks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartChoice {
    pub id: String,
    pub title: String,
    pub prompt: String,
    pub agent: SessionAgent,
    /// Who pays for the child: Gateway, or the person's own plan for `agent`. None from an older host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<Via>,
    pub model: Option<String>,
    pub permission_mode: PermissionMode,
    pub workspace: String,
    pub can_remember: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cross_project: bool,
    /// The pull request whose review the child joins: the card says so, and no saved answer skips it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<u64>,
    /// Where the child runs unless the person picks another place on the card: `local` or `cloud`. None from an
    /// older host, and for a review child, which always runs here: the card shows no Runs on choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    /// Whether this host can start the child in the cloud at all. The app greys Cloud when it can't, or when Gateway
    /// says why no cloud machine can start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cloud: bool,
}

impl StartChoice {
    /// Where the child works, as the start card says it.
    pub fn place(&self) -> String {
        match self.review {
            Some(number) => format!("Review subsession of pull request #{number} in {}", self.workspace),
            None => format!("New worktree in {}", self.workspace),
        }
    }

    /// Who pays, as the start card says it: "your ChatGPT plan" or "Nexus". None from an older host.
    pub fn payer(&self) -> Option<String> {
        match self.via? {
            Via::Subscription => self
                .agent
                .coding()
                .map(|agent| format!("your {} plan", agent.entry().identity.plan)),
            Via::Nexus => Some("Nexus".to_string()),
        }
    }
}
