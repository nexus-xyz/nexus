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
        ..SessionMcp::default()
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
            ..Default::default()
        },
    );
    let snapshot = include_str!("../../tests/fixtures/opencode-mcp-read-allows.txt");
    let expected_reads: Vec<_> = snapshot.lines().collect();
    let wildcards = ["nexus_*", "nexus_browser_*", "Nexus-extra_*", "Notes_Cloud_*"];
    let check_mcp_rules = |rules: &Map<String, Value>, effect, allow_reads| {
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
        assert_eq!(reads, if allow_reads { expected_reads.as_slice() } else { &[] });
    };
    assert_eq!(
        crate::harness::opencode_read_actions().collect::<Vec<_>>(),
        expected_reads
    );
    for (mode, agent, edit, rest, mcp_effect) in [
        (PermissionMode::Default, "build", "ask", "ask", "ask"),
        (PermissionMode::AcceptEdits, "build", "allow", "ask", "ask"),
        (PermissionMode::Plan, "plan", "ask", "ask", "deny"),
        (PermissionMode::BypassPermissions, "build", "allow", "allow", "allow"),
    ] {
        for allow_reads in [false, true] {
            let mut env = HashMap::new();
            with_mode(&mut env, mode, &mcp, allow_reads);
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
            check_mcp_rules(&permission, mcp_effect, allow_reads);
            check_mcp_rules(
                config["agent"]["plan"]["permission"]
                    .as_object()
                    .expect("plan permission map"),
                "deny",
                allow_reads,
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
                allow_reads,
            );
        }
    }
}

#[cfg(feature = "opencode")]
#[test]
fn settings_replacements_get_no_read_exceptions() {
    let mut env = HashMap::new();
    for replacement in ["nexus", "Nexus", "NEXUS"] {
        let mcp = delivered(
            &[replacement, "nexus_browser"],
            crate::mcp_servers::AppServers::default(),
        );
        with_mode(&mut env, PermissionMode::Default, &mcp, true);
        let config = config(&env);
        assert_eq!(
            config["agent"]["plan"]["permission"],
            json!({(format!("{replacement}_*")):"deny","nexus_browser_*":"deny"})
        );
        assert!(config["permission"].get("nexus_recall").is_none());
        assert!(config["permission"].get("nexus_browser_browser_read").is_none());
    }
}

#[cfg(feature = "opencode")]
#[test]
fn the_mode_keeps_the_gateway_provider_already_in_the_config() {
    let gateway = json!({"enabled_providers": ["nexus"], "model": "nexus/zai/glm-5.3", "provider": {"nexus": {}}});
    let mut env = HashMap::from([(CONFIG_VAR.to_string(), gateway.to_string())]);
    with_mode(&mut env, PermissionMode::AcceptEdits, &SessionMcp::default(), false);
    let config = config(&env);
    assert_eq!(config["enabled_providers"], json!(["nexus"]));
    assert_eq!(config["model"], "nexus/zai/glm-5.3");
    assert_eq!(config["permission"]["edit"], "allow");
    // A config that is not a JSON object is replaced, not merged.
    let mut env = HashMap::from([(CONFIG_VAR.to_string(), "not json".to_string())]);
    with_mode(&mut env, PermissionMode::Default, &SessionMcp::default(), false);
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
fn opencode_skips_non_ascii_server_names() {
    use crate::mcp_servers::{BROWSER, BUILTIN, browser, builtin, session_entries};

    let (nexus, mut values) =
        builtin(&[], "/app", "https://gateway.invalid", "gateway-token").expect("the built-in server");
    let (browser, browser_values) =
        browser(&[], "/app", "127.0.0.1:1234", "browser-token").expect("the browser server");
    values.extend(browser_values);
    let unicode = serde_json::from_value(json!({"name":"a😀b","command":"custom-server"})).expect("Settings server");

    let remote = serde_json::from_value(json!({"name":"docs😀","url":"https://mcp.example.test"}))
        .expect("remote Settings server");

    let McpDelivery::Session(servers) = Opencode.mcp_servers(&[nexus, browser, unicode, remote], &values) else {
        panic!("OpenCode should deliver its servers through ACP");
    };
    assert!(
        servers
            .launchable
            .values()
            .all(|server| server.inherited == InheritedEnv::NoCredentialsOrFence)
    );
    assert!(!servers.launchable.contains_key("a😀b"));

    let entries = session_entries("/app", "127.0.0.1:1234", "launch-token", &servers);
    assert_eq!(entries.names(), [BUILTIN, BROWSER]);
    assert_eq!(entries.invalid_names, ["a😀b"]);
    assert_eq!(entries.remote, ["docs😀"]);
    assert!(entries.left_out.is_empty());

    let unstarted = crate::mcp_servers::SessionMcp::unstarted(&servers);
    assert_eq!(unstarted.invalid_names, entries.invalid_names);
    assert_eq!(unstarted.remote, entries.remote);
    assert_eq!(unstarted.left_out, [BUILTIN, BROWSER]);
}

#[cfg(feature = "opencode")]
#[test]
fn the_app_server_uses_a_run_grant_without_embedding_its_token() {
    use crate::event::SessionAgent;
    use crate::orchestra::{self, SERVER, TOKEN_VAR};

    let mut spawn = crate::process::Spawn {
        program: "/opencode".into(),
        args: vec!["acp".into()],
        env: HashMap::from([(
            CONFIG_VAR.into(),
            json!({"model": "nexus/model", "mcp": {"other": {"enabled": false}}}).to_string(),
        )]),
        cwd: "/project".into(),
    };
    let mut grant = orchestra::Grant::new();
    grant.toolsets.crew = true;
    orchestra::inject(&mut spawn, SessionAgent::Opencode, &grant, 1234);
    let mcp = SessionMcp {
        app_servers: crate::mcp_servers::AppServers {
            session_tools: Some(grant.toolsets),
            ..Default::default()
        },
        ..Default::default()
    };
    with_mode(&mut spawn.env, PermissionMode::Default, &mcp);

    assert_eq!(spawn.args, ["acp"]);
    assert!(!spawn.env[CONFIG_VAR].contains(&grant.token));
    assert!(spawn.env.get(TOKEN_VAR) == Some(&grant.token));
    assert_eq!(spawn.env["NO_PROXY"], "127.0.0.1");
    let config = config(&spawn.env);
    assert_eq!(config["model"], "nexus/model");
    assert_eq!(config["mcp"]["other"], json!({"enabled": false}));
    assert_eq!(
        config["mcp"][SERVER],
        json!({
            "type": "remote",
            "url": format!("http://127.0.0.1:1234/mcp/{}", grant.agent_id),
            "enabled": true,
            "oauth": false,
            "timeout": 660000,
            "headers": {"Authorization": format!("Bearer {{env:{TOKEN_VAR}}}")},
        })
    );
    assert_eq!(mcp.names(), [SERVER]);
    assert!(mcp.servers.is_empty());
}

#[cfg(feature = "opencode")]
#[test]
fn app_tool_rules_apply_in_every_mode_and_keep_native_bash_off_with_terminal() {
    for terminal in [false, true] {
        let mcp = SessionMcp {
            app_servers: crate::mcp_servers::AppServers {
                session_tools: Some(crate::orchestra::Toolsets {
                    crew: true,
                    terminal,
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        };
        for (mode, effect, build_effect, native_bash) in [
            (PermissionMode::Default, "ask", "ask", "ask"),
            (PermissionMode::AcceptEdits, "ask", "ask", "ask"),
            (PermissionMode::Plan, "deny", "ask", "ask"),
            (PermissionMode::BypassPermissions, "allow", "allow", "allow"),
        ] {
            let mut env = HashMap::new();
            with_mode(&mut env, mode, &mcp);
            let config = config(&env);
            assert_eq!(
                config["permission"]["bash"],
                if terminal { "deny" } else { native_bash }
            );
            for (rules, effect) in [
                (&config["permission"], effect),
                (&config["agent"]["build"]["permission"], build_effect),
                (&config["agent"]["plan"]["permission"], "deny"),
            ] {
                assert_eq!(rules["nexus_app_*"], effect);
                assert_eq!(rules["nexus_app_list_sessions"], "allow");
                assert!(rules.get("nexus_app_wait_sessions").is_none());
                assert!(rules.get("nexus_app_start_session").is_none());
                assert!(rules.get("nexus_app_terminal_run").is_none());
                assert_eq!(
                    rules.get("nexus_app_terminal_read").and_then(Value::as_str),
                    terminal.then_some("allow")
                );
                if terminal {
                    assert_eq!(rules["bash"], "deny");
                }
                let keys = rules.as_object().expect("permission map");
                let mut keys = keys.keys().filter(|key| key.starts_with("nexus_app_"));
                assert_eq!(keys.next().map(String::as_str), Some("nexus_app_*"));
            }
            if !terminal {
                assert!(config["agent"]["plan"]["permission"].get("bash").is_none());
                assert!(config["agent"]["build"]["permission"].get("bash").is_none());
            }
        }
    }
}
