use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::*;
use crate::agent_launch::tests::{auto_request, fake_gateway};
use crate::event::SessionAgent;

#[tokio::test]
async fn codex_launch_keeps_each_hosts_tools_and_checks_web_policy_where_available() {
    nexus_client::install_tls();
    let root = std::env::temp_dir().join(format!("gateway-launch-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).expect("test root");
    let codex = root.join("codex");
    crate::process::write_fake_script(
        &codex,
        r#"#!/bin/sh
if [ "$1 $2" = "debug models" ]; then
    printf '%s' '{"models":[]}'
else
    printf '%s\n' "$TOOLS"
    printf '%s\n' "$@"
fi
"#,
    );
    let settings_reads = Arc::new(Mutex::new(0));
    let reads = settings_reads.clone();
    let (gateway, server) = fake_gateway(move |path, _| match path {
        "/v1/orgs/settings" => {
            let mut reads = reads.lock().unwrap();
            *reads += 1;
            (
                200,
                json!({"webSearch.engine": if *reads <= 2 { "borrowed" } else { "off" }}),
            )
        }
        "/v1/agents/sessions" => (200, json!({"id": "sess_launch", "team": "team", "access": "nexus"})),
        "/v1/models?status=all" => (200, json!({"data": []})),
        _ => (404, json!({})),
    })
    .await;
    let client = Client::new(nexus_client::ClientOptions::new(&gateway));
    let prices = RwLock::new(Catalog::default());
    let mut request = auto_request(Via::Nexus);
    request.agent = SessionAgent::Codex;
    request.cwd = root.clone();
    request.model = Some("gpt-example".into());
    request.args = Vec::new();

    for (kind, tool_names, blocked) in [
        ("desktop", &["nexus", "nexus_browser"][..], false),
        ("cloud", &["nexus"][..], false),
        ("cloud", &["nexus"][..], true),
        ("headless", &[][..], true),
        ("cli", &[][..], true),
    ] {
        let configure = |session_id: String, args| async move {
            assert_eq!(session_id, "sess_launch");
            Ok(HostSetup {
                args,
                env: HashMap::from([("TOOLS".into(), tool_names.join(","))]),
                configured_mcp: Some(tool_names.iter().map(|name| (*name).to_owned()).collect()),
                ..HostSetup::default()
            })
        };
        let placement = match kind {
            "desktop" => Placement::Desktop {
                usage_data: false,
                configure,
            },
            "cloud" => Placement::Cloud { configure },
            "headless" => Placement::Headless { configure },
            _ => Placement::CliServe { configure },
        };
        let started = Start {
            client: &client,
            gateway: &gateway,
            token: "test-token",
            data: &root,
            program: &codex,
            request: &request,
            launch_env: HashMap::new(),
            launch_home: None,
            auto: None,
            prices: &prices,
        }
        .run(placement, |_, _| {})
        .await
        .expect("launch");
        assert_eq!(started.nexus_session.as_deref(), Some("sess_launch"));
        let output = tokio::process::Command::new(&started.spawn.program)
            .args(&started.spawn.args)
            .env_clear()
            .envs(&started.spawn.env)
            .current_dir(&started.spawn.cwd)
            .output()
            .await
            .expect("fake Codex");
        assert!(output.status.success());
        let received = String::from_utf8(output.stdout).expect("fake Codex output");
        assert_eq!(received.lines().next(), Some(tool_names.join(",").as_str()), "{kind}");
        assert_eq!(
            received.contains("web_search=\"disabled\""),
            blocked,
            "{kind}: {received}"
        );
    }
    assert_eq!(*settings_reads.lock().unwrap(), 3);
    server.abort();
    std::fs::remove_dir_all(root).expect("test cleanup");
}

#[tokio::test]
async fn cloud_auto_reads_the_selected_codex_accounts_models_without_sending_usage_data() {
    nexus_client::install_tls();
    let root = std::env::temp_dir().join(format!("gateway-launch-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).expect("test root");
    let codex = root.join("codex");
    let account = root.join("selected-codex-account");
    crate::process::write_fake_script(
        &codex,
        r#"#!/bin/sh
case "$CODEX_HOME" in
    */selected-codex-account)
        printf '%s' '{"models":[{"slug":"gpt-installed","visibility":"list"}]}';;
    *)
        printf '%s' '{"models":[{"slug":"gpt-other-login","visibility":"list"}]}';;
esac
"#,
    );
    crate::plan_tier::remember(SessionAgent::Codex, Some(&account), Some("plus"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let received = seen.clone();
    let outdated_answer = Arc::new(AtomicBool::new(false));
    let outdated = outdated_answer.clone();
    let (gateway, server) = fake_gateway(move |path, body| match path {
        "/v1/orgs/settings" => (200, json!({"agentSubscriptions": true})),
        "/v1/agents/route" | "/v1/agents/sessions" => {
            received.lock().unwrap().push(serde_json::from_str::<Value>(body).unwrap());
            if path.ends_with("/route") && outdated.load(Ordering::Relaxed) {
                (200, json!({"result": "stop", "reason": "unavailable"}))
            } else if path.ends_with("/route") {
                (200, json!({"result": "use_plan", "model": "openai/gpt-installed", "providerModel": "gpt-installed"}))
            } else {
                (200, json!({"id": "sess_plan", "access": "subscription"}))
            }
        }
        "/v1/agents/check" => (200, json!({"allowed": true, "providerModel": "gpt-other-login"})),
        "/v1/models?status=all" => (200, json!({"data": [
            {"id": "openai/gpt-installed", "provider_model": "gpt-installed", "pricing": {"input": 1.0, "output": 2.0}},
            {"id": "openai/gpt-other-login", "provider_model": "gpt-other-login", "pricing": {"input": 1.0, "output": 2.0}}
        ]})),
        _ => (404, json!({})),
    }).await;
    let client = Client::new(nexus_client::ClientOptions::new(&gateway));
    let prices = RwLock::new(Catalog::default());
    let mut request = auto_request(Via::Subscription);
    request.agent = SessionAgent::Codex;
    request.cwd = root.clone();
    request.account_dir = Some(account.clone());
    request.args = Vec::new();

    let configure = |_, args| async {
        Ok(HostSetup {
            args,
            ..HostSetup::default()
        })
    };
    for (placement, expected_plan) in [
        (Placement::Cloud { configure }, None),
        (
            Placement::Desktop {
                usage_data: true,
                configure,
            },
            Some("plus"),
        ),
    ] {
        let started = Start {
            client: &client,
            gateway: &gateway,
            token: "test-token",
            data: &root,
            program: &codex,
            request: &request,
            launch_env: HashMap::new(),
            launch_home: None,
            auto: Some(AutoContext {
                prices: Some(&prices),
                installed: expected_plan
                    .map(|_| crate::agent_models::Model {
                        id: "gpt-installed".into(),
                        name: "GPT Installed".into(),
                        efforts: vec![],
                        synthetic_default: false,
                        resolved_id: None,
                        fast: false,
                    })
                    .into_iter()
                    .collect(),
                ..AutoContext::default()
            }),
            prices: &prices,
        }
        .run(placement, |_, _| {})
        .await
        .expect("launch");
        assert_eq!(started.model.as_deref(), Some("gpt-installed"));
        let mut bodies = seen.lock().expect("requests");
        assert_eq!(bodies.len(), 2);
        assert_eq!(
            bodies[0]["plans"][0]["models"],
            json!([{"id": "gpt-installed", "room": "left"}])
        );
        assert_eq!(bodies[1].get("plan").and_then(Value::as_str), expected_plan);
        bodies.clear();
    }
    outdated_answer.store(true, Ordering::Relaxed);
    let error = Start {
        client: &client,
        gateway: &gateway,
        token: "test-token",
        data: &root,
        program: &codex,
        request: &request,
        launch_env: HashMap::new(),
        launch_home: None,
        auto: Some(AutoContext::default()),
        prices: &prices,
    }
    .run(Placement::Cloud { configure }, |_, _| {})
    .await
    .expect_err("reject unlisted fallback");
    assert!(error.contains("gpt-other-login"), "{error}");
    assert_eq!(seen.lock().expect("requests").len(), 1, "no Gateway session opened");

    crate::plan_tier::forget(SessionAgent::Codex, Some(&account));
    server.abort();
    std::fs::remove_dir_all(root).expect("test cleanup");
}

#[test]
fn forwards_the_chosen_model_to_opencode_config() {
    assert_eq!(model_for_launch(Agent::Opencode, Some("m1"), Some("m1")), Some("m1"));
    for agent in [Agent::Claude, Agent::Codex, Agent::Antigravity] {
        assert_eq!(model_for_launch(agent, Some("m1"), Some("m1")), None);
        assert_eq!(model_for_launch(agent, None, Some("m1")), Some("m1"));
    }
}
