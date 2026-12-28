//! This app's local ACP registry ([`nexus_desktop_core::local_acp`]): the person's home folder, and the agents' CLI
//! configuration.

pub use nexus_desktop_core::local_acp::{Registry, allowed_policy, person_id};

/// The registry this app opens: the person's own, and a test's stand-in.
pub fn registry() -> Registry {
    Registry::at(crate::paths::local_acp_home())
}

#[cfg(target_os = "linux")]
pub(super) fn prepare_cli_config() -> Option<nexus_desktop_core::agent_cli_config::EmptyConfig> {
    use nexus_desktop_core::agent_cli_config;
    if !agent_cli_config::enabled() {
        return None;
    }
    crate::paths::agent_cli_config_dir()
        .as_deref()
        .and_then(agent_cli_config::EmptyConfig::prepare)
}

#[cfg(test)]
#[path = "local_acp_tests.rs"]
mod tests;
