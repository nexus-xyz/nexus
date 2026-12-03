use super::*;

#[cfg(feature = "opencode")]
fn config(env: &HashMap<String, String>) -> Value {
    serde_json::from_str(env.get(CONFIG_VAR).expect("config")).expect("json")
}

#[cfg(feature = "opencode")]
#[test]
fn each_modes_serialized_rules_put_reads_after_the_nexus_wildcard() {
    for (mode, agent, edit, rest, mcp) in [
        (PermissionMode::Default, "build", "ask", "ask", "ask"),
        (PermissionMode::AcceptEdits, "build", "allow", "ask", "ask"),
        (PermissionMode::Plan, "plan", "ask", "ask", "deny"),
        (PermissionMode::BypassPermissions, "build", "allow", "allow", "allow"),
    ] {
        let mut env = HashMap::new();
        with_mode(&mut env, mode);
        let config = config(&env);
        assert_eq!(config["default_agent"], agent);
        let permission = config["permission"].as_object().expect("permission map");
        let mut rules = permission.iter();
        for (key, effect) in [
            ("edit", edit),
            ("bash", rest),
            ("webfetch", rest),
            ("external_directory", rest),
            ("nexus_*", mcp),
        ] {
            assert_eq!(
                rules.next().map(|(k, v)| (k.as_str(), v.as_str())),
                Some((key, Some(effect)))
            );
        }
        assert!(rules.all(|(key, value)| key.starts_with("nexus_") && value == "allow"));
        for read in [
            "nexus_readConnector",
            "nexus_ask",
            "nexus_recall",
            "nexus_browser_browser_read",
            "nexus_browser_browser_screenshot",
        ] {
            assert_eq!(permission[read], "allow");
        }
        for write in ["nexus_writeConnector", "nexus_remember", "nexus_browser_browser_click"] {
            assert!(!permission.contains_key(write), "{write} must use the wildcard");
        }
    }
}

#[cfg(feature = "opencode")]
#[test]
fn the_mode_keeps_the_gateway_provider_already_in_the_config() {
    let gateway = json!({"enabled_providers": ["nexus"], "model": "nexus/zai/glm-5.3", "provider": {"nexus": {}}});
    let mut env = HashMap::from([(CONFIG_VAR.to_string(), gateway.to_string())]);
    with_mode(&mut env, PermissionMode::AcceptEdits);
    let config = config(&env);
    assert_eq!(config["enabled_providers"], json!(["nexus"]));
    assert_eq!(config["model"], "nexus/zai/glm-5.3");
    assert_eq!(config["permission"]["edit"], "allow");
    // A config that is not a JSON object is replaced, not merged.
    let mut env = HashMap::from([(CONFIG_VAR.to_string(), "not json".to_string())]);
    with_mode(&mut env, PermissionMode::Default);
    assert_eq!(config_keys(&env), ["default_agent", "permission"]);
}

#[cfg(feature = "opencode")]
fn config_keys(env: &HashMap<String, String>) -> Vec<String> {
    let mut keys: Vec<String> = config(env).as_object().expect("object").keys().cloned().collect();
    keys.sort();
    keys
}

#[test]
fn changing_permission_rules_needs_a_new_start() {
    let modes = ACP_PROFILE.modes.expect("modes");
    assert_eq!((modes.requested)(PermissionMode::Plan, None), Some("plan"));
    assert_eq!((modes.requested)(PermissionMode::AcceptEdits, None), Some("build"));
    assert_eq!((modes.requested)(PermissionMode::Auto, None), None);
    assert!((modes.at_start)(PermissionMode::Default, PermissionMode::Plan));
    assert!(Opencode.mode_change_requires_restart(PermissionMode::Default, PermissionMode::Plan));
    assert!((modes.at_start)(PermissionMode::Plan, PermissionMode::Default));
    assert!((modes.at_start)(PermissionMode::AcceptEdits, PermissionMode::Plan));
    assert!((modes.at_start)(
        PermissionMode::BypassPermissions,
        PermissionMode::Plan
    ));
    assert!(!(modes.at_start)(
        PermissionMode::AcceptEdits,
        PermissionMode::AcceptEdits
    ));
    assert!((modes.at_start)(PermissionMode::AcceptEdits, PermissionMode::Default));
    assert!((modes.at_start)(PermissionMode::Default, PermissionMode::AcceptEdits));
    assert!((modes.at_start)(
        PermissionMode::AcceptEdits,
        PermissionMode::BypassPermissions
    ));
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
