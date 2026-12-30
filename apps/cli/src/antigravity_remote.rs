//! `nexus agy` with phone control. With Phone control on (`nexus devices control on`) and session sync on, the CLI
//! runs Antigravity's own TUI in a terminal it owns (`agent_pty.rs`). The person uses the TUI as before. The phone can
//! send a message (typed into the TUI), stop the turn (Esc) and answer an approval (`1` allows once, Esc denies),
//! as the person would at the computer. `control.rs` reads what agy waits on from its conversation database.
//!
//! agy offers no hook a run can add for itself, and its shared server's API is not public. So the terminal is the only
//! way in. When the terminal cannot be made, agy runs as before: the phone reads the session only, and one line says
//! why.

pub mod control;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use control::Control;

/// agy's subcommands: none starts a conversation in the TUI.
const NOT_TUI: &[&str] = &[
    "acp",
    "agent",
    "agents",
    "agentview",
    "changelog",
    "conversations",
    "help",
    "install",
    "login",
    "logout",
    "mcp",
    "mic-serve",
    "models",
    "plugin",
    "plugins",
    "remote-control",
    "server",
    "update",
    "usage",
];

/// agy's options that run something other than its TUI here.
const NOT_HERE: &[&str] = &[
    "-p",
    "--print",
    "--prompt",
    "--hub",
    "-h",
    "--help",
    "-v",
    "--version",
    "--output-format",
    "--input-format",
];

/// agy's options that take one value.
const ONE_VALUE: &[&str] = &[
    "--add-dir",
    "--agent",
    "--conversation",
    "-r",
    "--resume",
    "--effort",
    "--hub-port",
    "-i",
    "--prompt-interactive",
    "--json-schema",
    "--log-file",
    "--mode",
    "--model",
    "--print-timeout",
    "--project",
    "--settings",
];

/// Whether `args` start agy's TUI on a conversation, which phone control needs: no subcommand, no print mode.
pub fn starts_tui(args: &[String]) -> bool {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            return true;
        }
        let name = arg.split_once('=').map_or(arg.as_str(), |(name, _)| name);
        if NOT_HERE.contains(&name) {
            return false;
        }
        if arg.contains('=') {
            continue;
        }
        if ONE_VALUE.contains(&name) {
            args.next();
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        return !NOT_TUI.contains(&arg.as_str());
    }
    true
}

/// The run's phone control, when Phone control is on and this run can use it: a TUI run in a terminal, with session
/// sync on. `profile`: agy's profile folder, which holds its conversations.
pub fn for_run(
    ctx: &crate::Context,
    core: &crate::client::Client,
    gateway: &str,
    args: &[String],
    profile: &Path,
) -> Option<Host> {
    use std::io::IsTerminal as _;
    if !ctx.interactive
        || !std::io::stdout().is_terminal()
        || !crate::session_log::enabled(ctx)
        || !starts_tui(args)
        || !crate::phone_control::on(core, ctx, gateway)
    {
        return None;
    }
    Some(Host {
        control: Control::new(profile.to_path_buf()),
    })
}

/// The run's terminal and its phone control.
pub struct Host {
    control: Control,
}

impl Host {
    /// The run's phone control, for the session log.
    pub fn control(&self) -> Control {
        self.control.clone()
    }

    /// Runs agy in the CLI's terminal. The outer error: that terminal could not be set up, and nothing ran.
    pub fn run(
        &self,
        command: &std::process::Command,
        env: &HashMap<String, String>,
        cwd: &Path,
    ) -> Result<std::io::Result<(i32, Option<String>)>, String> {
        crate::agent_pty::run(&self.control, command, env, cwd)
    }

    /// Says why phone control is off when the run falls back to agy as before.
    pub fn fell_back(&self, why: &str, say: impl Fn(&str)) {
        use crate::agent_pty::Relay as _;
        self.control.closed();
        say(&format!(
            "Phone control: off for this run ({why}). Your phone only reads it."
        ));
    }
}

/// agy's conversation database for `id` under `profile`, once agy has written it.
pub fn database(profile: &Path, id: &str) -> Option<PathBuf> {
    use nexus_client::agent_entries::Agent;
    nexus_client::local_agents::agents::local(Agent::Antigravity).transcript(profile, Path::new(""), id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn only_a_conversation_in_the_tui_takes_phone_control() {
        for tui in [
            &[][..],
            &["--model", "usage", "--continue"],
            &["-i", "fix the tests"],
            &["--conversation", "server"],
            &["--", "usage"],
        ] {
            assert!(starts_tui(&args(tui)), "{tui:?}");
        }
        for other in [
            &["-p", "hi"][..],
            &["--print=hi"],
            &["--hub"],
            &["usage"],
            &["--model", "x", "acp"],
            &["server", "start"],
        ] {
            assert!(!starts_tui(&args(other)), "{other:?}");
        }
    }
}
