//! Local agents start without the person's `nexus` CLI config. With [`FLAG`] on, a coding agent's `NEXUS_CONFIG`
//! names a config of its own, in a folder of this app's, which holds no sign-in. So `nexus` run from the agent's shell
//! does not act with the long-lived key that `nexus auth login` saved in `~/.nexus/factory/config.json`: it reads as
//! signed out. The agent keeps what the app hands it for its run (its session key, the built-in server's token).
//!
//! Nexus's own agent is left as it is: it is the `nexus` CLI, and keeps its conversations beside the CLI's config.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use nexus_workbench::event::SessionAgent;

/// The switch: `on`, `1` or `true`. Off, which is the default, agents start with the app's own environment, as before.
pub const FLAG: &str = "NEXUS_DESKTOP_AGENT_EMPTY_CLI_CONFIG";

/// The variable the `nexus` CLI reads its config path from.
pub const CONFIG_ENV: &str = nexus_credentials::machine_key::CLI_CONFIG_ENV;

/// The config's file name in the agents' folder. The app never writes it: the CLI reads a missing config as signed out.
pub const FILE: &str = "config.json";

/// Whether [`FLAG`] is on in this process, read once, so every launch of a run agrees.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_on(std::env::var(FLAG).ok().as_deref()))
}

fn flag_on(value: Option<&str>) -> bool {
    value.is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "on" | "1" | "true"))
}

/// Point a coding agent's `NEXUS_CONFIG` at [`FILE`] in `dir`, made if missing. Nexus's own agent, and a launch without
/// a folder (no data folder on this computer, or one that cannot be made), keep `env` as it is.
pub fn apply(env: &mut HashMap<String, String>, agent: SessionAgent, dir: Option<&Path>) {
    if agent.coding().is_none() {
        return;
    }
    let Some(dir) = dir else { return };
    if let Err(error) = std::fs::create_dir_all(dir) {
        eprintln!(
            "nexus-desktop: agent CLI config: {} could not be made, so the agent keeps the CLI's own config: {error}",
            dir.display()
        );
        return;
    }
    // Windows compares names without case: a differently cased copy would still reach the agent.
    env.retain(|name, _| !(cfg!(windows) && name.eq_ignore_ascii_case(CONFIG_ENV)));
    env.insert(CONFIG_ENV.into(), dir.join(FILE).to_string_lossy().into_owned());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_is_off_unless_turned_on() {
        for value in [None, Some(""), Some("0"), Some("off"), Some("yes")] {
            assert!(!flag_on(value), "{value:?}");
        }
        for value in ["on", "1", "true", " On "] {
            assert!(flag_on(Some(value)), "{value}");
        }
    }

    #[test]
    fn a_coding_agent_gets_an_empty_config_and_keeps_its_own_variables() {
        let dir = std::env::temp_dir().join(format!("nexus-agent-cli-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut env = HashMap::from([
            ("NEXUS_API_KEY".to_string(), "nxa_session".to_string()),
            ("NEXUS_MCP_TOKEN".to_string(), "nxa_tools".to_string()),
            (CONFIG_ENV.to_string(), "/home/a/.nexus/factory/config.json".to_string()),
        ]);
        apply(&mut env, SessionAgent::Claude, Some(&dir));
        let config = std::path::PathBuf::from(&env[CONFIG_ENV]);
        assert_eq!(config, dir.join(FILE));
        assert!(dir.is_dir(), "the folder is made");
        assert!(!config.exists(), "nothing is written: the CLI reads it as signed out");
        assert_eq!(env["NEXUS_API_KEY"], "nxa_session");
        assert_eq!(env["NEXUS_MCP_TOKEN"], "nxa_tools");

        // The CLI finds no sign-in there.
        let read = |name: &str| env.get(name).cloned();
        let path = nexus_client::config::default_config_path(&read);
        assert_eq!(path, config);
        assert_eq!(nexus_client::config::load_config(&path, &read).api_key, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nexus_s_own_agent_and_a_launch_without_a_folder_are_left_alone() {
        let before = HashMap::from([(CONFIG_ENV.to_string(), "/home/a/.nexus/factory/config.json".to_string())]);
        let mut env = before.clone();
        apply(&mut env, SessionAgent::Nexus, Some(Path::new("/nowhere")));
        assert_eq!(env, before);
        apply(&mut env, SessionAgent::Codex, None);
        assert_eq!(env, before);
    }
}
