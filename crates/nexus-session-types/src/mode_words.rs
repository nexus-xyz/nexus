//! The permission modes' names and what each does, in the menus' order, in the agent's own words where it has them.

use crate::event::{PermissionMode, SessionAgent};

/// The permission modes in the menu's order, Claude Desktop's, with Claude's
/// own names and words. Bypass permissions sits after a line. Another agent says some in its own words (`mode_words`).
pub const MODES: [(PermissionMode, &str, &str); 5] = [
    (PermissionMode::Default, "Manual", "Asks before each edit and command."),
    (
        PermissionMode::AcceptEdits,
        "Accept edits",
        "Edits files on its own. Asks before other commands.",
    ),
    (
        PermissionMode::Plan,
        "Plan",
        "Reads and plans. Changes nothing until you approve.",
    ),
    (
        PermissionMode::Auto,
        "Auto",
        "Runs without asking. A safety check reviews each action first.",
    ),
    (
        PermissionMode::BypassPermissions,
        "Bypass permissions",
        "Never asks. Use it only in a sandbox or a virtual machine.",
    ),
];

/// A mode's name and what it does, in the agent's own words where the design gives them
/// (Codex's), else Claude's (`MODES`).
pub fn mode_words(agent: SessionAgent, mode: PermissionMode) -> (&'static str, &'static str) {
    if agent == SessionAgent::Acp {
        return ("Agent managed", "The agent decides when to ask");
    }
    agent
        .permission_settings()
        .map(|settings| (settings, "The agent decides when to ask"))
        .unwrap_or_else(|| match (agent, mode) {
            (SessionAgent::Codex, PermissionMode::Default) => (
                "Ask for approval",
                "Asks before it edits files outside the project or uses the internet.",
            ),
            (SessionAgent::Codex, PermissionMode::Auto) => {
                ("Approve for me", "Asks only for actions a reviewer flags as unsafe.")
            }
            (SessionAgent::Codex, PermissionMode::BypassPermissions) => (
                "Full access",
                "Any file on this computer and the internet, without asking.",
            ),
            _ => MODES
                .iter()
                .find(|(each, ..)| *each == mode)
                .map_or(("Manual", ""), |&(_, name, hint)| (name, hint)),
        })
}
