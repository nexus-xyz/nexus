use super::*;

fn launch(agent: ClientAgent, route: Route, variables: &[(&str, &str)]) -> HashMap<String, String> {
    let (_, env) = agents::agent_launch(
        agent,
        LaunchOptions {
            route,
            core_url: "https://gateway.example",
            api_key: "nx_test",
            session_id: "session_test",
            team: None,
            model: None,
            model_catalog: None,
            web_search: false,
            args: Vec::new(),
            env: variables
                .iter()
                .map(|&(name, value)| (name.into(), value.into()))
                .collect(),
        },
    );
    env
}

#[test]
fn subscription_launch_removes_plan_overrides_in_any_windows_spelling() {
    for (agent, canonical, mixed) in [
        (ClientAgent::Claude, "ANTHROPIC_API_KEY", "Anthropic_Api_Key"),
        (ClientAgent::Codex, "OPENAI_API_KEY", "OpenAi_Api_Key"),
        (ClientAgent::Antigravity, "GOOGLE_API_KEY", "Google_Api_Key"),
    ] {
        let env = launch(
            agent,
            Route::Subscription,
            &[(canonical, "canonical"), (mixed, "mixed")],
        );
        assert!(!env.contains_key(canonical), "{agent:?}");
        assert_eq!(
            env.get(mixed).map(String::as_str),
            (!cfg!(windows)).then_some("mixed"),
            "{agent:?}"
        );
    }
}

#[test]
fn gateway_launch_keeps_nexus_credentials_over_other_windows_spellings() {
    for (agent, canonical, mixed) in [
        (ClientAgent::Claude, "ANTHROPIC_AUTH_TOKEN", "Anthropic_Auth_Token"),
        (ClientAgent::Codex, agents::CODEX_KEY_ENV, "Nexus_Api_Key"),
        (
            ClientAgent::Opencode,
            "NEXUS_OPENCODE_API_KEY",
            "Nexus_OpenCode_Api_Key",
        ),
    ] {
        let env = launch(agent, Route::Gateway, &[(canonical, "ambient"), (mixed, "mixed")]);
        assert_eq!(env.get(canonical).map(String::as_str), Some("nx_test"), "{agent:?}");
        assert_eq!(
            env.get(mixed).map(String::as_str),
            (!cfg!(windows)).then_some("mixed"),
            "{agent:?}"
        );
    }
}

#[test]
fn opencode_gateway_launch_removes_ambient_config_in_any_windows_spelling() {
    let env = launch(
        ClientAgent::Opencode,
        Route::Gateway,
        &[("OpenCode_Config", "ambient.json"), ("OpenCode_Config_Content", "{}")],
    );
    let config: serde_json::Value = serde_json::from_str(&env["OPENCODE_CONFIG_CONTENT"]).expect("injected config");
    assert_eq!(config["enabled_providers"], serde_json::json!(["nexus"]));
    assert_eq!(
        env.get("OpenCode_Config").map(String::as_str),
        (!cfg!(windows)).then_some("ambient.json")
    );
    assert_eq!(
        env.get("OpenCode_Config_Content").map(String::as_str),
        (!cfg!(windows)).then_some("{}")
    );
}

#[test]
fn the_shared_settings_source_uses_windows_profile_variable_casing() {
    let home = Path::new("home");
    for (agent, canonical, mixed, fallback) in [
        (
            SessionAgent::Claude,
            "CLAUDE_CONFIG_DIR",
            "Claude_Config_Dir",
            ".claude",
        ),
        (SessionAgent::Codex, "CODEX_HOME", "Codex_Home", ".codex"),
    ] {
        let mut env = HashMap::from([(mixed.into(), "source profile".into())]);
        assert_eq!(agent_home_in(agent, home, &env, false), Some(home.join(fallback)));
        assert_eq!(
            agent_home_in(agent, home, &env, true),
            Some(PathBuf::from("source profile"))
        );
        let expected = if cfg!(windows) {
            PathBuf::from("source profile")
        } else {
            super::home().join(fallback)
        };
        assert_eq!(agent_home(agent, &env), Some(expected));
        env.insert(canonical.into(), "exact profile".into());
        assert_eq!(
            agent_home_in(agent, home, &env, true),
            Some(PathBuf::from("exact profile"))
        );
    }
}

#[test]
fn conflicting_windows_profile_spellings_do_not_share_settings() {
    let agent = SessionAgent::Codex;
    let home = Path::new("home");
    let mut env = HashMap::from([
        ("Codex_Home".into(), "first account".into()),
        ("codex_home".into(), "second account".into()),
    ]);
    assert_eq!(agent_home_in(agent, home, &env, false), Some(home.join(".codex")));
    assert_eq!(agent_home_in(agent, home, &env, true), None);

    env.insert("codex_home".into(), "first account".into());
    assert_eq!(
        agent_home_in(agent, home, &env, true),
        Some(PathBuf::from("first account"))
    );
}

#[tokio::test]
async fn a_child_receives_the_selected_account_profile() {
    for (agent, canonical, other_case) in [
        (SessionAgent::Claude, "CLAUDE_CONFIG_DIR", "Claude_Config_Dir"),
        (SessionAgent::Codex, "CODEX_HOME", "Codex_Home"),
        (SessionAgent::Nexus, "NEXUS_CONFIG_DIR", "Nexus_Config_Dir"),
        #[cfg(feature = "grok")]
        (SessionAgent::Grok, "GROK_HOME", "Grok_Home"),
        (SessionAgent::Opencode, "OPENCODE_CONFIG_DIR", "OpenCode_Config_Dir"),
        #[cfg(feature = "copilot")]
        (SessionAgent::Copilot, "COPILOT_HOME", "Copilot_Home"),
        #[cfg(feature = "vibe")]
        (SessionAgent::Vibe, "VIBE_HOME", "Vibe_Home"),
    ] {
        let selected = "selected profile";
        let ambient = "ambient profile";
        let mut env = HashMap::from([(other_case.into(), ambient.into())]);
        accounts::set_account_dir_env(&mut env, agent, Path::new(selected));
        let expected_other = (!cfg!(windows)).then_some(ambient);
        // Check the map before Windows collapses case variants in its environment block.
        assert_eq!(env.get(other_case).map(String::as_str), expected_other, "{agent:?}");

        let (program, args) = if cfg!(windows) {
            let root = std::env::var("SystemRoot").expect("Windows system directory");
            let program = Path::new(&root).join("System32").join("cmd.exe");
            env.insert("SystemRoot".into(), root);
            (program, vec!["/D".into(), "/C".into(), "set".into()])
        } else {
            (PathBuf::from("/usr/bin/env"), Vec::new())
        };
        let child = nexus_workbench::process::spawn(&nexus_workbench::process::Spawn {
            program,
            args,
            env,
            cwd: std::env::temp_dir(),
        })
        .expect("start environment probe");
        let output = child.wait_with_output().await.expect("read child environment");
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let profiles: HashMap<_, _> = stdout
            .lines()
            .filter_map(|line| line.split_once('='))
            .filter(|(name, _)| name.eq_ignore_ascii_case(canonical))
            .collect();
        assert_eq!(profiles.get(canonical).copied(), Some(selected), "{agent:?}");
        assert_eq!(profiles.get(other_case).copied(), expected_other, "{agent:?}");
    }
}
