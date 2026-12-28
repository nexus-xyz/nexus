//! The permission modes a session agent offers, and their words: the menus' order and names, which mode an agent
//! starts in, and whether it takes Auto or a local plan. Plain functions of the agent, from its `Harness` and
//! `nexus-agents` entry.

use nexus_workbench::event::{PermissionMode, SessionAgent};

pub use nexus_session_types::mode_words::{MODES, mode_words};

/// Whether `agent` takes Auto: Gateway's router picks its model, so it needs a route through Gateway (Claude Code,
/// Codex). An agent that runs only on its plan, and Nexus's own agent, take none.
pub fn takes_auto(agent: SessionAgent) -> bool {
    agent
        .coding()
        .is_some_and(|coding| coding.entry().billing.gateway.is_some())
}

/// The mode `agent` starts in: `picked` when the agent offers it, else its default.
pub fn mode_for_agent(agent: SessionAgent, picked: Option<PermissionMode>) -> PermissionMode {
    let behavior = nexus_workbench::harness::harness(agent);
    picked
        .filter(|mode| behavior.offered_modes().contains(mode))
        .unwrap_or_else(|| behavior.default_mode())
}

/// Whether `agent` offers a plan on this computer (the person's own subscription).
pub fn local_plan_agent(agent: SessionAgent) -> bool {
    nexus_workbench::harness::harness(agent).offers_local_plan()
}

/// A mode's label and hint for permissions UI that still uses the pre-canon copy (side chat, legacy panels).
pub fn permission_copy(agent: SessionAgent, mode: PermissionMode) -> (&'static str, &'static str) {
    if agent == SessionAgent::Acp {
        return mode_words(agent, mode);
    }
    agent
        .permission_settings()
        .map(|settings| (settings, "The agent decides when to ask"))
        .unwrap_or_else(|| {
            let (_, label, hint) = MODES
                .iter()
                .copied()
                .find(|(each, ..)| *each == mode)
                .unwrap_or(MODES[0]);
            (label, hint)
        })
}
