//! What the screens need to know about an agent before a session of it runs: which "/" names it reads, its reasoning
//! levels, its permission modes and where its sessions run. Fixed values, so an app that starts no agent (the browser
//! app) shows the same choices as Desktop.
//!
//! `nexus-workbench`'s `Harness` still says these for the running agent, one file per agent. Its test
//! `the_screens_facts_are_each_harness_own` fails when the two differ: change both together.

use crate::event::{Effort, PermissionMode, SessionAgent};

/// Metadata-only probes that work before the harness opens a conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillProbe {
    Claude,
    Codex,
}

/// Every Nexus mode, in the default picker order.
pub const EVERY_MODE: [PermissionMode; 5] = [
    PermissionMode::Default,
    PermissionMode::AcceptEdits,
    PermissionMode::Plan,
    PermissionMode::Auto,
    PermissionMode::BypassPermissions,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentFacts {
    /// A session reports its own "/" commands.
    pub native_commands: bool,
    pub skill_probe: Option<SkillProbe>,
    /// Whether the composer offers reasoning effort.
    pub effort_selection: bool,
    /// Whether this agent accepts Persistent when the selected model advertises it.
    pub persistent_effort: bool,
    /// The reasoning levels the composers offer when the model's own list is unknown. Empty: they offer none.
    pub usual_efforts: &'static [Effort],
    /// The Nexus modes the agent supports.
    pub offered_modes: &'static [PermissionMode],
    /// The mode a new desktop Code session uses when the person has no saved choice.
    pub default_mode: PermissionMode,
    /// The message to show when this agent does not offer Auto.
    pub no_auto_reason: Option<&'static str>,
    /// Whether this harness takes only allow-once or deny without a message.
    pub uses_simple_approvals: bool,
    /// Its sessions never run on a remote server: only on this computer, in the app or its background service.
    pub local_only: bool,
}

impl AgentFacts {
    /// Whether the harness accepts a level advertised by a model. An unlisted level is never implied.
    pub fn accepts_advertised_effort(&self, effort: Effort) -> bool {
        effort != Effort::Persistent || self.persistent_effort
    }
}

/// What the screens need to know about `agent`.
pub fn facts(agent: SessionAgent) -> AgentFacts {
    match agent {
        SessionAgent::Claude => AgentFacts {
            native_commands: true,
            skill_probe: Some(SkillProbe::Claude),
            effort_selection: true,
            persistent_effort: false,
            usual_efforts: &[Effort::Low, Effort::Medium, Effort::High, Effort::Xhigh, Effort::Max],
            offered_modes: &EVERY_MODE,
            default_mode: PermissionMode::Auto,
            no_auto_reason: None,
            uses_simple_approvals: false,
            local_only: false,
        },
        SessionAgent::Codex => AgentFacts {
            native_commands: false,
            skill_probe: Some(SkillProbe::Codex),
            effort_selection: true,
            persistent_effort: true,
            usual_efforts: &[
                Effort::Low,
                Effort::Medium,
                Effort::High,
                Effort::Xhigh,
                Effort::Max,
                Effort::Ultra,
            ],
            offered_modes: &EVERY_MODE,
            default_mode: PermissionMode::Auto,
            no_auto_reason: None,
            uses_simple_approvals: false,
            local_only: false,
        },
        SessionAgent::Nexus => AgentFacts {
            native_commands: false,
            skill_probe: None,
            effort_selection: true,
            persistent_effort: false,
            usual_efforts: &[],
            offered_modes: &EVERY_MODE,
            default_mode: PermissionMode::Auto,
            no_auto_reason: None,
            uses_simple_approvals: false,
            local_only: false,
        },
        SessionAgent::Acp => AgentFacts {
            native_commands: true,
            skill_probe: None,
            effort_selection: false,
            persistent_effort: false,
            usual_efforts: &[],
            offered_modes: &[],
            default_mode: PermissionMode::Default,
            no_auto_reason: Some("This agent manages its own permissions."),
            uses_simple_approvals: true,
            local_only: true,
        },
        SessionAgent::Antigravity => AgentFacts {
            native_commands: true,
            skill_probe: None,
            effort_selection: true,
            persistent_effort: false,
            usual_efforts: &[Effort::Low, Effort::Medium, Effort::High],
            offered_modes: &EVERY_MODE,
            default_mode: PermissionMode::Auto,
            no_auto_reason: None,
            uses_simple_approvals: false,
            local_only: true,
        },
        #[cfg(feature = "opencode")]
        SessionAgent::Opencode => AgentFacts {
            native_commands: true,
            skill_probe: None,
            effort_selection: true,
            persistent_effort: false,
            usual_efforts: &[],
            offered_modes: &[
                PermissionMode::Default,
                PermissionMode::AcceptEdits,
                PermissionMode::Auto,
                PermissionMode::BypassPermissions,
                PermissionMode::Plan,
            ],
            default_mode: PermissionMode::Auto,
            no_auto_reason: None,
            uses_simple_approvals: false,
            local_only: false,
        },
        #[cfg(feature = "grok")]
        SessionAgent::Grok => AgentFacts {
            native_commands: true,
            skill_probe: None,
            effort_selection: true,
            persistent_effort: false,
            usual_efforts: &[Effort::Low, Effort::Medium, Effort::High],
            offered_modes: &[PermissionMode::Default, PermissionMode::Plan, PermissionMode::Auto],
            default_mode: PermissionMode::Default,
            no_auto_reason: None,
            uses_simple_approvals: false,
            local_only: true,
        },
        #[cfg(feature = "copilot")]
        SessionAgent::Copilot => AgentFacts {
            native_commands: true,
            skill_probe: None,
            effort_selection: true,
            persistent_effort: false,
            usual_efforts: &[],
            offered_modes: &[
                PermissionMode::Default,
                PermissionMode::Plan,
                PermissionMode::Auto,
                PermissionMode::BypassPermissions,
            ],
            default_mode: PermissionMode::Default,
            no_auto_reason: None,
            uses_simple_approvals: false,
            local_only: true,
        },
        #[cfg(feature = "vibe")]
        SessionAgent::Vibe => AgentFacts {
            native_commands: false,
            skill_probe: None,
            effort_selection: true,
            persistent_effort: false,
            usual_efforts: &[],
            offered_modes: &[
                PermissionMode::Default,
                PermissionMode::AcceptEdits,
                PermissionMode::Auto,
                PermissionMode::BypassPermissions,
            ],
            default_mode: PermissionMode::Default,
            no_auto_reason: None,
            uses_simple_approvals: false,
            local_only: true,
        },
        #[cfg(feature = "muse")]
        SessionAgent::Muse => AgentFacts {
            native_commands: false,
            skill_probe: None,
            effort_selection: true,
            persistent_effort: false,
            usual_efforts: &[
                Effort::Disabled,
                Effort::Minimal,
                Effort::Low,
                Effort::Medium,
                Effort::High,
                Effort::Xhigh,
                Effort::Max,
                Effort::Ultra,
            ],
            offered_modes: &[
                PermissionMode::Default,
                PermissionMode::AcceptEdits,
                PermissionMode::Plan,
                PermissionMode::Auto,
                PermissionMode::BypassPermissions,
            ],
            default_mode: PermissionMode::Default,
            no_auto_reason: None,
            uses_simple_approvals: false,
            local_only: true,
        },
    }
}

/// True when the running `agent` needs a new start to use `next` given its launch mode.
pub fn mode_change_requires_restart(agent: SessionAgent, started: PermissionMode, next: PermissionMode) -> bool {
    match agent {
        // Its subagents keep the permission rules of the launch.
        #[cfg(feature = "opencode")]
        SessionAgent::Opencode => {
            let rules = |mode| match mode {
                PermissionMode::Default | PermissionMode::Plan => 0,
                PermissionMode::AcceptEdits => 1,
                PermissionMode::Auto => 2,
                PermissionMode::BypassPermissions => 3,
            };
            rules(started) != rules(next)
        }
        // Its reviewer starts with the process.
        #[cfg(feature = "grok")]
        SessionAgent::Grok => (started == PermissionMode::Auto) != (next == PermissionMode::Auto),
        // Plan runs without subagents.
        #[cfg(feature = "copilot")]
        SessionAgent::Copilot => (started == PermissionMode::Plan) != (next == PermissionMode::Plan),
        _ => {
            let _ = (started, next);
            false
        }
    }
}

pub fn mode_restart_notice(agent: &str) -> String {
    format!("{agent} takes this permission mode only as it starts. Stop the session, then pick it.")
}
