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

/// Every tool of Nexus's three servers is allowed in every mode and in both agents, after the server wildcards: Nexus
/// decides each call by the session's mode. Another server's tools follow the mode.
#[cfg(feature = "opencode")]
#[test]
fn each_mode_allows_every_nexus_tool_after_the_server_wildcards() {
    use crate::orchestra::{SERVER, Toolsets};

    for terminal in [false, true] {
        let mcp = delivered(
            &["nexus", "nexus_browser", "db", SERVER],
            crate::mcp_servers::AppServers {
                nexus: true,
                browser: true,
                session_tools: Some(Toolsets {
                    crew: true,
                    report: true,
                    terminal,
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let nexus_allows: Vec<String> = crate::nexus_tools::by_server()
            .into_iter()
            .flat_map(|(server, tools)| tools.into_iter().map(move |tool| format!("{server}_{tool}")))
            .collect();
        let check_rules = |rules: &Map<String, Value>, effect, native: &[(&str, &str)]| {
            let mut expected = native.to_vec();
            expected.extend(["nexus_*", "nexus_browser_*", "db_*", "nexus_app_*"].map(|key| (key, effect)));
            expected.extend(nexus_allows.iter().map(|key| (key.as_str(), "allow")));
            if terminal && native.is_empty() {
                expected.push(("bash", "deny"));
            }
            let actual: Vec<_> = rules
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str().expect("permission effect")))
                .collect();
            assert_eq!(actual, expected);
        };
        for (mode, agent, edit, rest, outside, effect) in [
            (PermissionMode::Default, "build", "ask", "ask", "ask", "ask"),
            (PermissionMode::AcceptEdits, "build", "allow", "ask", "ask", "ask"),
            (PermissionMode::Auto, "build", "allow", "allow", "ask", "ask"),
            (PermissionMode::Plan, "plan", "ask", "ask", "ask", "deny"),
            (
                PermissionMode::BypassPermissions,
                "build",
                "allow",
                "allow",
                "allow",
                "allow",
            ),
        ] {
            let mut env = HashMap::new();
            with_mode(&mut env, mode, &mcp);
            let config = config(&env);
            assert_eq!(config["default_agent"], agent);
            check_rules(
                config["permission"].as_object().expect("permission map"),
                effect,
                &[
                    ("edit", edit),
                    ("bash", if terminal { "deny" } else { rest }),
                    ("webfetch", rest),
                    ("external_directory", outside),
                ],
            );
            check_rules(
                config["agent"]["plan"]["permission"]
                    .as_object()
                    .expect("permission map"),
                "deny",
                &[],
            );
            let build_effect = if mode == PermissionMode::Plan { "ask" } else { effect };
            check_rules(
                config["agent"]["build"]["permission"]
                    .as_object()
                    .expect("permission map"),
                build_effect,
                &[],
            );
        }
    }
}

/// A server the person configured under a Nexus server's name, or one whose actions overlap a Nexus server's, gets no
/// allow: Nexus does not decide its calls.
#[cfg(feature = "opencode")]
#[test]
fn settings_replacements_and_overlapping_names_get_no_allows() {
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
    // A configured `nexus_app` server's actions start with the built-in server's prefix: they stay under its own rule.
    let mcp = delivered(
        &["nexus", "nexus_app"],
        crate::mcp_servers::AppServers {
            nexus: true,
            ..Default::default()
        },
    );
    with_mode(&mut env, PermissionMode::Default, &mcp);
    let config = config(&env);
    assert_eq!(config["permission"]["nexus_recall"], "allow");
    assert!(config["permission"].get("nexus_app_start_session").is_none());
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
    assert_eq!((levels.value)(Effort::Persistent), None);
}

#[test]
fn opencode_skips_non_ascii_and_reserved_server_names() {
    use crate::mcp_servers::{BROWSER, BUILTIN, browser, builtin, session_entries};

    let (nexus, mut values) =
        builtin(&[], "/app", "https://gateway.invalid", "gateway-token").expect("the built-in server");
    let (browser, browser_values) =
        browser(&[], "/app", "127.0.0.1:1234", "browser-token").expect("the browser server");
    values.extend(browser_values);
    let unicode = serde_json::from_value(json!({"name":"a😀b","command":"custom-server"})).expect("Settings server");

    let remote = serde_json::from_value(json!({"name":"docs😀","url":"https://mcp.example.test"}))
        .expect("remote Settings server");

    let shadow =
        serde_json::from_value(json!({"name":"nexus.app","command":"custom-server"})).expect("Settings server");
    let reserved =
        serde_json::from_value(json!({"name":"nexus_app","command":"custom-server"})).expect("Settings server");
    let McpDelivery::Session(servers) =
        Opencode.mcp_servers(&[nexus, browser, unicode, remote, shadow, reserved], &values)
    else {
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
    assert_eq!(entries.invalid_names, ["a😀b", "nexus.app", "nexus_app"]);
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
    let entry = orchestra::inject(&mut spawn, SessionAgent::Opencode, &grant, 1234).expect("ACP server entry");
    let mcp = SessionMcp {
        servers: vec![entry.clone()],
        app_servers: crate::mcp_servers::AppServers {
            session_tools: Some(grant.toolsets),
            ..Default::default()
        },
        ..Default::default()
    };
    with_mode(&mut spawn.env, PermissionMode::Default, &mcp);

    assert_eq!(spawn.args, ["acp"]);
    assert!(!spawn.env[CONFIG_VAR].contains(&grant.token));
    assert!(!spawn.env.contains_key(TOKEN_VAR));
    assert_eq!(spawn.env["NO_PROXY"], "127.0.0.1");
    let config = config(&spawn.env);
    assert_eq!(config["model"], "nexus/model");
    assert_eq!(config["mcp"]["other"], json!({"enabled": false}));
    assert!(config["mcp"].get(SERVER).is_none());
    assert_eq!(entry["type"], "http");
    assert_eq!(entry["name"], SERVER);
    assert_eq!(entry["url"], format!("http://127.0.0.1:1234/mcp/{}", grant.agent_id));
    assert_eq!(entry["headers"][0]["name"], "Authorization");
    assert!(entry["headers"][0]["value"] == format!("Bearer {}", grant.token));
    assert!(entry.get("command").is_none());
}

#[test]
fn opencode_uses_the_steering_extension_only_when_advertised() {
    use crate::driver::{Out, Protocol, Say, Start};
    use serde_json::Value;

    let sent = |outputs: Vec<Out>| {
        outputs
            .into_iter()
            .find_map(|out| match out {
                Out::Reply(line) => serde_json::from_str::<Value>(&line).ok(),
                _ => None,
            })
            .expect("ACP request")
    };
    let start = Start {
        mode: PermissionMode::Default,
        model: None,
        effort: None,
        fast: false,
        native_id: "thread",
        resume: false,
        fork: false,
        cwd: "/project",
        rewind: None,
        rewind_required: false,
        on_subscription: false,
        instructions: None,
        prompt: None,
        name: None,
        incognito: false,
    };
    let steer = || Say::LinkedSteer {
        seq: 11,
        text: "Redirect".into(),
        setup_authority: None,
    };
    let refused = [Out::LinkedSteer { seq: 11, taken: false }];
    for advertised in [Value::Null, json!(false), json!(true)] {
        let mut driver = crate::acp::Driver::new(&start, ACP_PROFILE);
        let request = sent(driver.open());
        let new = sent(
            driver.read(
                &json!({"id":request["id"],"result":{"protocolVersion":1,
            "_meta":{"steering":{"supported":advertised}}}})
                .to_string(),
            ),
        );
        driver.read(&json!({"id":new["id"],"result":{"sessionId":"session"}}).to_string());
        let prompt = sent(driver.say(Say::User {
            text: "Work".into(),
            images: Vec::new(),
        }));
        if advertised != true {
            assert_eq!(driver.say(steer()), refused, "{advertised}");
            continue;
        }
        let injection = sent(driver.say(steer()));
        assert_eq!(injection["method"], "_session/steering");
        assert_eq!(
            injection["params"],
            json!({"sessionId":"session","prompt":[{"type":"text","text":"Redirect"}]})
        );
        let ended = driver.read(&json!({"id":prompt["id"],"result":{"stopReason":"end_turn"}}).to_string());
        assert_eq!(ended.iter().filter(|out| matches!(out, Out::Result { .. })).count(), 1);
        assert_eq!(
            driver.read(
                &json!({"id":injection["id"],"result":{"outcome":"promptRequired",
            "reason":"noRunningTurn"}})
                .to_string()
            ),
            refused
        );
        assert_eq!(driver.say(steer()), refused);
    }
}
