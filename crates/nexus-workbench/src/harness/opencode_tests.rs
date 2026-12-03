use super::*;

#[cfg(feature = "opencode")]
fn config(env: &HashMap<String, String>) -> Value {
    serde_json::from_str(env.get(CONFIG_VAR).expect("config")).expect("json")
}

#[cfg(feature = "opencode")]
fn delivered(names: &[&str], app_servers: crate::mcp_servers::AppServers) -> SessionMcp {
    SessionMcp {
        servers: names.iter().map(|name| json!({"name":name})).collect(),
        app_servers,
        remote: vec!["remote".into()],
        left_out: vec!["unstarted".into()],
    }
}

#[cfg(feature = "opencode")]
#[test]
fn each_modes_serialized_rules_put_reads_after_the_server_wildcards() {
    let mcp = delivered(
        &["nexus", "nexus_browser", "Nexus-extra", "Notes.Cloud"],
        crate::mcp_servers::AppServers {
            nexus: true,
            browser: true,
        },
    );
    let snapshot = include_str!("../../tests/fixtures/opencode-mcp-read-allows.txt");
    let expected_reads: Vec<_> = snapshot.lines().collect();
    let wildcards = ["nexus_*", "nexus_browser_*", "Nexus-extra_*", "Notes_Cloud_*"];
    let check_mcp_rules = |rules: &Map<String, Value>, effect| {
        let mut rules = rules.iter();
        for key in wildcards {
            assert_eq!(
                rules.next().map(|(k, v)| (k.as_str(), v.as_str())),
                Some((key, Some(effect)))
            );
        }
        let reads: Vec<_> = rules
            .map(|(key, value)| {
                assert_eq!(value, "allow");
                key.as_str()
            })
            .collect();
        assert_eq!(reads, expected_reads);
    };
    for (mode, agent, edit, rest, mcp_effect) in [
        (PermissionMode::Default, "build", "ask", "ask", "ask"),
        (PermissionMode::AcceptEdits, "build", "allow", "ask", "ask"),
        (PermissionMode::Plan, "plan", "ask", "ask", "deny"),
        (PermissionMode::BypassPermissions, "build", "allow", "allow", "allow"),
    ] {
        let mut env = HashMap::new();
        with_mode(&mut env, mode, &mcp);
        let config = config(&env);
        assert_eq!(config["default_agent"], agent);
        let mut permission = config["permission"].as_object().expect("permission map").clone();
        for (action, effect) in [
            ("edit", edit),
            ("bash", rest),
            ("webfetch", rest),
            ("external_directory", rest),
        ] {
            assert_eq!(permission.shift_remove(action), Some(json!(effect)));
        }
        check_mcp_rules(&permission, mcp_effect);
        check_mcp_rules(
            config["agent"]["plan"]["permission"]
                .as_object()
                .expect("plan permission map"),
            "deny",
        );
        let build_effect = if mode == PermissionMode::Plan {
            "ask"
        } else {
            mcp_effect
        };
        check_mcp_rules(
            config["agent"]["build"]["permission"]
                .as_object()
                .expect("build permission map"),
            build_effect,
        );
    }
}

#[cfg(feature = "opencode")]
#[test]
fn settings_replacements_and_overlapping_names_get_no_read_exceptions() {
    let mut env = HashMap::new();
    for replacement in ["nexus", "Nexus", "NEXUS"] {
        let mcp = delivered(
            &[replacement, "nexus_browser"],
            crate::mcp_servers::AppServers::default(),
        );
        with_mode(&mut env, PermissionMode::Default, &mcp);
        let config = config(&env);
        assert_eq!(
            config["agent"]["plan"]["permission"],
            json!({(format!("{replacement}_*")):"deny","nexus_browser_*":"deny"})
        );
        assert!(config["permission"].get("nexus_recall").is_none());
        assert!(config["permission"].get("nexus_browser_browser_read").is_none());
    }
    let mcp = delivered(
        &["nexus", "nexus_browser_browser", "nexus_browser"],
        crate::mcp_servers::AppServers {
            nexus: true,
            browser: true,
        },
    );
    with_mode(&mut env, PermissionMode::Plan, &mcp);
    let config = config(&env);
    assert_eq!(config["permission"]["nexus_recall"], "allow");
    assert!(config["permission"].get("nexus_browser_browser_read").is_none());
}

#[cfg(feature = "opencode")]
#[test]
fn the_mode_keeps_the_gateway_provider_already_in_the_config() {
    let gateway = json!({"enabled_providers": ["nexus"], "model": "nexus/zai/glm-5.3", "provider": {"nexus": {}}});
    let mut env = HashMap::from([(CONFIG_VAR.to_string(), gateway.to_string())]);
    with_mode(&mut env, PermissionMode::AcceptEdits, &SessionMcp::default());
    let config = config(&env);
    assert_eq!(config["enabled_providers"], json!(["nexus"]));
    assert_eq!(config["model"], "nexus/zai/glm-5.3");
    assert_eq!(config["permission"]["edit"], "allow");
    // A config that is not a JSON object is replaced, not merged.
    let mut env = HashMap::from([(CONFIG_VAR.to_string(), "not json".to_string())]);
    with_mode(&mut env, PermissionMode::Default, &SessionMcp::default());
    assert_eq!(config_keys(&env), ["agent", "default_agent", "permission"]);
}

#[cfg(feature = "opencode")]
fn config_keys(env: &HashMap<String, String>) -> Vec<String> {
    let mut keys: Vec<String> = config(env).as_object().expect("object").keys().cloned().collect();
    keys.sort();
    keys
}

#[test]
fn reasoning_levels_are_opencodes_variant_ids() {
    let levels = ACP_PROFILE.levels.expect("levels");
    assert_eq!(levels.option, "effort");
    assert_eq!((levels.value)(Effort::Disabled), Some("none"));
    assert_eq!((levels.value)(Effort::Xhigh), Some("xhigh"));
    assert_eq!((levels.value)(Effort::Max), Some("max"));
    assert_eq!((levels.value)(Effort::Ultra), None);
}

#[test]
fn opencode_delivers_session_servers_and_keeps_the_fence_in_the_builtin_launcher() {
    use crate::mcp_servers::{BROWSER, BUILTIN, browser, builtin, session_entries, with_fence};

    let (mut nexus, mut values) =
        builtin(&[], "/app", "https://gateway.invalid", "gateway-token").expect("the built-in server");
    let (browser, browser_values) =
        browser(&[], "/app", "127.0.0.1:1234", "browser-token").expect("the browser server");
    values.extend(browser_values);
    let [session_var, token_var] = [nexus_client::fence::SESSION_VAR, nexus_client::fence::TOKEN_VAR];
    let fence = [(session_var.into(), "cs_test".into()), (token_var.into(), "7".into())];
    with_fence(&mut nexus, &mut values, &fence);

    let McpDelivery::Session(servers) = Opencode.mcp_servers(&[nexus, browser], &values) else {
        panic!("OpenCode should deliver its servers through ACP");
    };
    assert!(
        servers
            .launchable
            .values()
            .all(|server| server.inherited == InheritedEnv::NoCredentials)
    );
    let inherited = [
        session_var,
        token_var,
        nexus_local_agents::agents::OPENCODE_KEY_ENV,
        "NEXUS_API_KEY",
    ]
    .map(|key| (key.into(), "inherited".into()));
    let builtin = crate::mcp_launch::command(&servers.launchable[BUILTIN], inherited.clone());
    let browser = crate::mcp_launch::command(&servers.launchable[BROWSER], inherited);
    assert!(
        builtin
            .get_envs()
            .any(|(key, value)| key == session_var && value == Some("cs_test".as_ref()))
    );
    assert!(
        builtin
            .get_envs()
            .any(|(key, value)| key == token_var && value == Some("7".as_ref()))
    );
    assert!(
        browser
            .get_envs()
            .any(|(key, value)| key == session_var && value.is_none())
    );
    assert!(
        browser
            .get_envs()
            .any(|(key, value)| key == token_var && value.is_none())
    );
    assert_eq!(servers.launchable[BUILTIN].env[session_var], "cs_test");
    assert_eq!(servers.launchable[BUILTIN].env[token_var], "7");
    assert!(!servers.launchable[BROWSER].env.contains_key(session_var));
    assert!(!servers.launchable[BROWSER].env.contains_key(token_var));

    let entries = session_entries("/app", "127.0.0.1:1234", "launch-token", &servers);
    assert_eq!(entries.names(), [BUILTIN, BROWSER]);
    let content = serde_json::to_string(&entries.servers).expect("ACP server entries");
    for value in [session_var, token_var, "gateway-token", "browser-token"] {
        assert!(!content.contains(value));
    }
}
