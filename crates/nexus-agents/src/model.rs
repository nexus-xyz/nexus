//! A model as an installed coding agent reports it.

use serde::{Deserialize, Serialize};

use crate::Effort;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub efforts: Vec<Effort>,
    /// The picker added this row to show the model the agent uses by default.
    #[serde(skip)]
    pub synthetic_default: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_id: Option<String>,
    /// The agent reports a fast speed for it: Codex's `priority` service tier. Claude Code reports none; nexus-session-types'
    /// `fast_mode::supports_fast` lists its fast models.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fast: bool,
}
