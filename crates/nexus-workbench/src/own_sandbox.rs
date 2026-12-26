//! An agent's own sandbox that did not start. Claude Code then runs its commands without it and says so only on its
//! stderr. Codex's commands fail, and it may run them again outside the sandbox. So the session says it, with the reason
//! and the way to fix it. Nexus's own sandbox is [`crate::agent_sandbox`].

use serde_json::Value;

use crate::event::SessionAgent;

/// Whether these settings (`get_settings`'s `effective`) turn Claude Code's sandbox on for `platform`.
pub(crate) fn asked(settings: &Value, platform: &str) -> bool {
    let Some(sandbox) = settings.get("sandbox") else {
        return false;
    };
    let left_out = sandbox
        .get("enabledPlatforms")
        .and_then(Value::as_array)
        .is_some_and(|platforms| !platforms.iter().any(|name| name.as_str() == Some(platform)));
    sandbox.get("enabled").and_then(Value::as_bool) == Some(true) && !left_out
}

/// Claude Code's name for this platform in its `enabledPlatforms`.
pub(crate) fn platform() -> &'static str {
    match std::env::consts::OS {
        "linux" if std::env::var_os("WSL_DISTRO_NAME").is_some() => "wsl",
        other => other,
    }
}

/// The programs `agent`'s sandbox needs that are not on `path`, the PATH its commands run with.
pub(crate) fn missing(agent: SessionAgent, path: &str) -> Vec<&'static str> {
    if !cfg!(target_os = "linux") {
        return vec![];
    }
    [("bwrap", "bubblewrap"), ("socat", "socat")]
        .into_iter()
        .filter(|(program, _)| *program != "socat" || agent == SessionAgent::Claude)
        .filter(|(program, _)| !std::env::split_paths(path).any(|dir| dir.join(program).is_file()))
        .map(|(_, package)| package)
        .collect()
}

/// How the person lets bubblewrap start on a system that has it and does not allow it. Ubuntu 24.04 ships the profile
/// that allows it in a package of its own, and later versions have it on.
pub fn system_fix() -> String {
    let set = |path: &str| std::fs::read_to_string(path).is_ok_and(|text| text.trim() == "1");
    let restricted = set("/proc/sys/kernel/apparmor_restrict_unprivileged_userns")
        && !std::path::Path::new("/etc/apparmor.d/bwrap-userns-restrict").exists();
    if restricted {
        "Ubuntu does not let bubblewrap start a sandbox until its profile is on. To turn it on, run: sudo apt install \
         apparmor-profiles && sudo cp /usr/share/apparmor/extra-profiles/bwrap-userns-restrict /etc/apparmor.d/ && \
         sudo apparmor_parser -r /etc/apparmor.d/bwrap-userns-restrict. Then restart the agent."
            .into()
    } else {
        "This system does not let bubblewrap start a sandbox. Allow unprivileged user namespaces, then restart the \
         agent."
            .into()
    }
}

/// Why it did not start.
#[derive(Debug, PartialEq)]
pub(crate) enum Why {
    Missing(Vec<&'static str>),
    /// The system lets no sandbox start inside another one.
    Nested,
    System,
    Unknown,
}

/// `protected`: the Nexus sandbox holds the agent. `starts`: what [`crate::Host::own_sandbox_starts`] found.
pub(crate) fn why(protected: bool, starts: Option<bool>, missing: Vec<&'static str>) -> Why {
    match starts {
        _ if !missing.is_empty() => Why::Missing(missing),
        Some(false) if protected => Why::Nested,
        Some(false) => Why::System,
        _ => Why::Unknown,
    }
}

/// What the session says.
pub(crate) fn notice(agent: SessionAgent, protected: bool, why: &Why) -> String {
    let what = match (agent, protected) {
        (SessionAgent::Codex, true) => {
            "Codex's own sandbox could not start in this session. The Nexus sandbox is on and still limits which files \
             this agent can change. Codex's commands fail inside its own sandbox, so it can run them without it, and \
             then they can use the network. In Auto mode that needs only its automatic review. In Ask first mode it \
             asks you."
        }
        (SessionAgent::Codex, false) => {
            "Codex's own sandbox could not start in this session. Its commands fail inside it, so Codex can run them \
             without it, and then they can change files outside the project folder and use the network. In Auto mode \
             that needs only its automatic review. In Ask first mode it asks you."
        }
        (_, true) => {
            "Claude Code's own sandbox is on in your settings, but it could not start in this session. The Nexus \
             sandbox is on and still limits which files this agent can change. Only Claude Code's own rules, such as \
             its network rules, do not apply."
        }
        (_, false) => {
            "Claude Code's own sandbox is on in your settings, but it could not start, so it is off in this session. \
             Commands this agent runs can change files outside the project folder and use the network without its \
             limits."
        }
    };
    let fix = match why {
        Why::Missing(missing) => format!(
            "It needs {}, which Nexus did not find on this computer. Install {}, then restart the agent.",
            missing.join(" and "),
            if missing.len() == 1 { "it" } else { "them" }
        ),
        Why::Nested => "This system does not let one sandbox start inside another.".into(),
        Why::System => system_fix(),
        Why::Unknown if agent == SessionAgent::Claude => {
            "Run /sandbox in Claude Code in a terminal to see what to do, then restart the agent.".into()
        }
        Why::Unknown => "Your system may not allow it.".into(),
    };
    format!("{what} {fix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_settings_that_turn_it_on_here_ask_for_the_sandbox() {
        assert!(asked(&json!({"sandbox": {"enabled": true}}), "linux"));
        assert!(asked(
            &json!({"sandbox": {"enabled": true, "enabledPlatforms": ["macos", "linux"]}}),
            "linux"
        ));
        for settings in [
            json!({}),
            json!(null),
            json!({"sandbox": {}}),
            json!({"sandbox": {"enabled": false}}),
            json!({"sandbox": {"enabled": true, "enabledPlatforms": ["macos"]}}),
        ] {
            assert!(!asked(&settings, "linux"), "{settings}");
        }
    }

    #[test]
    fn a_missing_program_is_the_reason_before_the_system_is() {
        assert_eq!(why(false, Some(false), vec!["socat"]), Why::Missing(vec!["socat"]));
        assert_eq!(why(true, Some(false), vec![]), Why::Nested);
        assert_eq!(why(false, Some(false), vec![]), Why::System);
        assert_eq!(why(false, Some(true), vec![]), Why::Unknown);
        assert_eq!(why(true, None, vec![]), Why::Unknown);
    }

    #[test]
    fn the_words_say_whether_nexus_still_protects_and_what_to_do() {
        use SessionAgent::{Claude, Codex};
        let open = notice(Claude, false, &Why::Missing(vec!["socat"]));
        assert!(open.contains("can change files outside the project folder"), "{open}");
        assert!(open.contains("needs socat") && open.contains("Install it"), "{open}");
        for agent in [Claude, Codex] {
            let held = notice(agent, true, &Why::Nested);
            assert!(held.contains("Nexus sandbox is on and still limits"), "{held}");
            assert!(!held.contains("outside the project folder"), "{held}");
            assert!(held.contains("inside another"), "{held}");
        }
        assert!(notice(Claude, false, &Why::Unknown).contains("/sandbox"));
        let codex = notice(Codex, false, &Why::System);
        assert!(
            codex.contains("In Auto mode") && codex.contains("restart the agent"),
            "{codex}"
        );
        let both = Why::Missing(vec!["bubblewrap", "socat"]);
        assert!(notice(Claude, false, &both).contains("bubblewrap and socat"));
    }
}
