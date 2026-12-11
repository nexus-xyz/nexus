//! Claude Code on a cloud machine: it runs there on either route. A plan session signs in on the machine itself, with
//! Anthropic's own sign-in.

use nexus_agents::{Agent, Claude};

use nexus_credentials::Kind;

use super::{Check, CloudAgent, FirstRun, InstructionsFile};
use crate::event::Via;

/// What the host says when Claude starts on a cloud machine on the person's plan, and the machine has no Claude
/// sign-in yet. The app shows Anthropic's link, and the code the person pastes finishes the sign-in there.
pub const SIGN_IN_ON_MACHINE: &str = "Sign in to Claude on this machine first. It uses Anthropic's own sign-in.";

impl CloudAgent for Claude {
    fn checks(&self) -> &'static [Check] {
        &[Check::Claude, Check::Github]
    }

    fn refused(&self, _via: Via) -> Option<&'static str> {
        None
    }

    /// `~/.claude/CLAUDE.md`. The machine's setup does not honor `CLAUDE_CONFIG_DIR`: nothing sets it there.
    fn instructions(&self) -> Option<InstructionsFile> {
        let profile = &Agent::Claude.entry().profile;
        Some(InstructionsFile {
            var: None,
            dir: profile.dir,
            name: profile.instructions?,
            report: "claudeMd",
        })
    }

    fn plan_sign_in(&self) -> Option<Kind> {
        Some(Kind::PlanSignIn(nexus_credentials::Provider::Anthropic))
    }

    /// `~/.claude.json`: onboarding done, so Claude Code starts without its welcome, and its own updates off.
    fn first_run(&self) -> Option<FirstRun> {
        Some(FirstRun {
            file: ".claude.json",
            marks: &[("hasCompletedOnboarding", true), ("autoUpdates", false)],
            report: "claude",
        })
    }
}
