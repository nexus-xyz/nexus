//! The names in the Code composer's "/" menu: what an app asks (`wb_code_skills`) and the answer. The read itself is
//! `nexus-workbench`'s, on the machine that runs the agent.

use serde::{Deserialize, Serialize};

use crate::event::{SessionAgent, Via};

pub const CALL: &str = "wb_code_skills";
pub const FEATURE: &str = "code-skills";
/// The host answers `source: "mcp"`. An older host ignores `source` and runs its full read, so ask only a host with this.
pub const MCP_FEATURE: &str = "code-skills-mcp";

/// What one read of the composer's inventory covers. Each source lands on its own, so a slow one never holds back a
/// fast one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The harness's commands and skills: a live session's own, or a metadata probe's.
    #[default]
    Harness,
    /// The MCP prompts a live session reported: the session's own, or the project's last saved list. Never a probe.
    Mcp,
}

/// `wb_code_skills`' arguments: the target and the source it reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    #[serde(flatten)]
    pub target: Target,
    #[serde(default)]
    pub source: Source,
}

/// Claude Code names an MCP server's prompt `mcp__<server>__<prompt>` in its slash commands.
pub const MCP_PREFIX: &str = "mcp__";

/// The MCP prompts among a session's reported commands.
pub fn mcp_names(commands: &[String]) -> Vec<String> {
    commands
        .iter()
        .filter(|name| name.starts_with(MCP_PREFIX))
        .take(1000)
        .cloned()
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "target", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Target {
    Project {
        project_id: String,
        agent: SessionAgent,
        via: Via,
    },
    Session {
        thread_id: String,
    },
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub commands: Option<Vec<String>>,
    pub skills: Vec<String>,
    /// [`Source::Mcp`]'s answer: `mcp__<server>__<prompt>` names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<String>,
    /// The MCP names come from a saved list, not from a running session.
    #[serde(default, rename = "mcpSaved", skip_serializing_if = "std::ops::Not::not")]
    pub mcp_saved: bool,
}
