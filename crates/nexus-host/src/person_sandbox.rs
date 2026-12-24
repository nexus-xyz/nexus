//! The person's sandbox settings in a local engine that an app other than Nexus for desktop starts. Desktop's binary
//! sets both before it runs the service, and then nothing here applies. A server's host has neither setting.
//!
//! - The agent sandbox (`NEXUS_DESKTOP_AGENT_SANDBOX`). This engine cannot make that sandbox, so each agent, probe and
//!   shared terminal that needs it is refused with the reason. The saved sessions stay readable.
//! - Antigravity's Sandbox switch (Settings, Agents), read from the shared `settings.json` each time agy starts.

use std::io;
use std::path::Path;
use std::sync::Arc;

use nexus_desktop_core::{agent_sandbox as policy, settings};
use nexus_workbench::agent_sandbox::Use;
use nexus_workbench::event::SessionAgent;
use nexus_workbench::process::Spawn;

/// What the person reads where they start an agent.
const REFUSED: &str = "The agent sandbox is on, and this app cannot start agents in it. Use Nexus for desktop for this session, or unset NEXUS_DESKTOP_AGENT_SANDBOX to run agents without the sandbox.";

/// Applies both settings to this process, before it serves. What the app's binary set first stays.
pub(crate) fn apply() {
    if policy::enabled() {
        nexus_workbench::agent_sandbox::install(refuse, policy::this_policy);
    }
    crate::local::set_antigravity_sandbox(Arc::new(|| {
        settings::config_dir().is_some_and(|dir| antigravity_sandboxed(&settings::path(&dir)))
    }));
}

fn refuse(_: &Spawn, _: SessionAgent, _: Option<&str>, purpose: Use<'_>) -> io::Result<Option<Spawn>> {
    match purpose {
        Use::Agent(nexus_workbench::agent_sandbox::Policy::Exempt, _)
        | Use::Probe(nexus_workbench::agent_sandbox::Policy::Exempt, ..) => Ok(None),
        _ => Err(io::Error::other(REFUSED)),
    }
}

/// The switch in the settings file at `path`. A file that does not read may hold a switch that is on, so agy then runs
/// in its sandbox.
fn antigravity_sandboxed(path: &Path) -> bool {
    match settings::read_for_update(path) {
        Ok(settings) => settings.antigravity_sandboxed(),
        Err(reason) => {
            eprintln!("nexus-host: Antigravity runs with its sandbox on. {reason}");
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agy_runs_in_its_sandbox_when_the_settings_do_not_read() {
        let dir = tempfile::tempdir().expect("a folder");
        let file = settings::path(dir.path());
        assert!(!antigravity_sandboxed(&file), "no settings yet: off");
        std::fs::write(&file, "{ not json").expect("write");
        assert!(antigravity_sandboxed(&file));
    }
}
