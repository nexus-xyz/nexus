//! The Nexus tools that a session's agent has now, as the host lists them. The agent finds its own tools, and the ones
//! of the person's MCP servers, by itself: this host does not know them.

use serde_json::Value;

use crate::{Workbench, orchestra};

/// A tool's name, and what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub description: Option<String>,
}

impl Tool {
    /// A tool of an MCP `tools/list`.
    pub fn of(definition: &Value) -> Option<Tool> {
        Some(Tool {
            name: definition["name"].as_str()?.to_owned(),
            description: definition["description"].as_str().map(str::to_owned),
        })
    }
}

impl Workbench {
    /// What this process serves the session's run. None: no agent with Nexus tools is running.
    pub fn granted_tools(&self, session: &str) -> Option<Vec<Tool>> {
        let live = self.live(session)?;
        let toolsets = live.state().grant.as_ref()?.toolsets;
        let steers = toolsets.terminal && self.live_steering(session, live.agent);
        let listed = orchestra::definitions(toolsets, steers, self.config().subsession_agents);
        Some(listed.iter().filter_map(Tool::of).collect())
    }
}
