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
