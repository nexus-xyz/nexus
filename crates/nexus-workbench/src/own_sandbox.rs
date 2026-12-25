//! An agent's own sandbox that the person turned on and that could not start. Claude Code then runs its commands without
//! it and says so only on its stderr, so the session says it. Nexus's own sandbox is [`crate::agent_sandbox`].

use serde_json::Value;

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
        "linux" => "linux",
        "macos" => "macos",
        other => other,
    }
}

/// The programs Claude Code's sandbox needs that are not on this computer's PATH.
pub(crate) fn missing() -> Vec<&'static str> {
    if !cfg!(target_os = "linux") {
        return vec![];
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    [("bwrap", "bubblewrap"), ("socat", "socat")]
        .into_iter()
        .filter(|(program, _)| !std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
        .map(|(_, package)| package)
        .collect()
}

/// What the session says. `protected`: the Nexus sandbox holds this agent.
pub(crate) fn notice(protected: bool, missing: &[&str]) -> String {
    let what = if protected {
        "Claude Code's own sandbox is on in your settings, but it could not start in this session. The Nexus sandbox is \
         on and still limits which files this agent can change. Only Claude Code's own rules, such as its network \
         rules, do not apply."
    } else {
        "Claude Code's own sandbox is on in your settings, but it could not start, so it is off in this session. \
         Commands this agent runs can change files outside the project folder and use the network without its limits."
    };
    let fix = match missing {
        [] if protected => "This system may not let one sandbox start inside another.".to_owned(),
        [] => {
            "Your system may not allow it: Ubuntu 24.04, for example, does not by default. Run /sandbox in Claude Code in \
               a terminal to see what to do, then restart the agent."
                .to_owned()
        }
        missing => format!(
            "It needs {}, which Nexus did not find on this computer. Install {}, then restart the agent.",
            missing.join(" and "),
            if missing.len() == 1 { "it" } else { "them" }
        ),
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
    fn the_words_say_whether_nexus_still_protects_and_what_to_do() {
        let open = notice(false, &["socat"]);
        assert!(open.contains("can change files outside the project folder"), "{open}");
        assert!(open.contains("needs socat") && open.contains("Install it"), "{open}");
        let held = notice(true, &[]);
        assert!(held.contains("Nexus sandbox is on and still limits"), "{held}");
        assert!(!held.contains("outside the project folder"), "{held}");
        let ruled = notice(false, &[]);
        assert!(ruled.contains("Ubuntu") && ruled.contains("/sandbox"), "{ruled}");
        assert!(notice(false, &["bubblewrap", "socat"]).contains("bubblewrap and socat"));
    }
}
