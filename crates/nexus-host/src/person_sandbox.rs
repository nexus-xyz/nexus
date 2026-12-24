//! The person's sandbox settings in a local engine that an app other than Nexus for desktop starts. Desktop's binary
//! sets both before it runs the service, and then nothing here applies. A server's host has neither setting.
//!
//! - The agent sandbox (`NEXUS_DESKTOP_AGENT_SANDBOX`). This engine cannot make that sandbox, so each agent, probe and
//!   shared terminal that needs it is refused with the reason. The saved sessions stay readable.
//! - Antigravity's Sandbox switch (Settings, Agents), read from the shared `settings.json` each time agy starts.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nexus_desktop_core::{agent_sandbox as policy, settings};
use nexus_workbench::agent_sandbox::{Policy, Unavailable, Use};
use nexus_workbench::event::SessionAgent;
use nexus_workbench::process::Spawn;

/// What the person reads where they start an agent.
const REFUSED: &str =
    "The agent sandbox is on, and this app cannot start agents in it. To start this agent, turn the sandbox off.";

/// Applies both settings to this process, before it serves. What the app's binary set first stays.
pub(crate) fn apply() {
    if policy::enabled() {
        nexus_workbench::agent_sandbox::install(refuse, policy::this_policy);
    }
    crate::local::set_antigravity_sandbox(Arc::new(|| {
        shared_settings().is_some_and(|path| antigravity_sandboxed(&path))
    }));
}

/// The settings that this engine was started with (`--settings`), else those of the Nexus app on this computer.
fn shared_settings() -> Option<PathBuf> {
    let named = crate::local::settings().map(|file| file.path.clone());
    named.or_else(|| settings::config_dir().map(|dir| settings::path(&dir)))
}

fn refuse(_: &Spawn, _: SessionAgent, _: Option<&str>, purpose: Use<'_>) -> io::Result<Option<Spawn>> {
    match purpose {
        Use::Agent(Policy::Exempt, _) | Use::Probe(Policy::Exempt, ..) => Ok(None),
        _ => Err(io::Error::other(Unavailable(REFUSED.into()))),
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
