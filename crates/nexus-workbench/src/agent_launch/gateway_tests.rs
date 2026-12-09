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
    let mut request = auto_request(Via::Nexus);
    request.agent = SessionAgent::Codex;
    request.cwd = root.clone();
    request.model = Some("gpt-example".into());
    request.args = Vec::new();

    for (kind, tool_names, engine, blocked) in [
        ("desktop", &["nexus", "nexus_browser"][..], Some("borrowed"), false),
        ("cloud", &["nexus"][..], Some("borrowed"), false),
        ("cloud", &["nexus"][..], Some("off"), true),
        ("cloud", &["nexus"][..], None, true),
        ("headless", &[][..], Some("borrowed"), true),
        ("cli", &[][..], Some("borrowed"), true),
    ] {
        let settings_read = Arc::new(AtomicBool::new(false));
        let read = settings_read.clone();
        let (gateway, server) = fake_gateway(move |path, _| match path {
            "/v1/orgs/settings" => {
                read.store(true, Ordering::Relaxed);
                match engine {
                    Some(engine) => (200, json!({"webSearch.engine": engine})),
                    None => (503, json!({})),
                }
            }
            "/v1/agents/sessions" => (200, json!({"id": "sess_launch", "team": "team", "access": "nexus"})),
            "/v1/models?status=all" => (200, json!({"data": []})),
            _ => (404, json!({})),
        })
        .await;
        let client = Client::new(nexus_client::ClientOptions::new(&gateway));
        let prices = RwLock::new(Catalog::default());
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
        let output = crate::process::async_command(&started.spawn.program)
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
        assert_eq!(
            settings_read.load(Ordering::Relaxed),
            matches!(kind, "desktop" | "cloud")
        );
        server.abort();
    }
    std::fs::remove_dir_all(root).expect("test cleanup");
}

#[tokio::test]
async fn cloud_launch_omits_plan_telemetry_even_when_the_tier_is_known() {
    nexus_client::install_tls();
    let root = std::env::temp_dir().join(format!("gateway-launch-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).expect("test root");
    let account = root.join("known-codex-account");
    let codex = root.join("codex");
    crate::process::write_fake_script(&codex, "#!/bin/sh\nprintf '%s' '{\"models\":[]}'\n");
    crate::plan_tier::remember(SessionAgent::Codex, Some(&account), Some("plus"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let received = seen.clone();
    let (gateway, server) = fake_gateway(move |path, body| match path {
        "/v1/agents/sessions" => {
            let body = serde_json::from_str::<Value>(body).expect("session JSON");
            received.lock().expect("session requests").push(body);
            (200, json!({"id": "sess_plan", "access": "nexus"}))
        }
        "/v1/models?status=all" => (200, json!({"data": []})),
        _ => (404, json!({})),
    })
    .await;
    let client = Client::new(nexus_client::ClientOptions::new(&gateway));
    let prices = RwLock::new(Catalog::default());
    let mut request = auto_request(Via::Nexus);
    request.agent = SessionAgent::Codex;
    request.cwd = root.clone();
    request.account_dir = Some(account.clone());
    request.model = Some("gpt-example".into());
    request.args = Vec::new();

    let configure = |_, args| async {
        Ok(HostSetup {
            args,
            ..HostSetup::default()
        })
    };
    for placement in [
        Placement::Cloud { configure },
        Placement::Desktop {
            usage_data: true,
            configure,
        },
    ] {
        Start {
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
    }
    let bodies = seen.lock().expect("requests");
    assert_eq!(bodies.len(), 2);
    assert!(bodies[0].get("plan").is_none());
    assert_eq!(bodies[1]["plan"], "plus");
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
