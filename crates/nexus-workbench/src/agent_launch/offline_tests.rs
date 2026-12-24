//! A launch on the person's own plan while Nexus cannot be reached.

use std::sync::{Arc, Mutex};

use serde_json::json;

use super::*;
use crate::agent_launch::test_gateway::fake_gateway;
use crate::agent_launch::tests::auto_request;
use crate::computer::BillingPayer;
use crate::event::SessionAgent;

const KEY: &str = "nx_the_sign_ins_own_key";
const SCOPE: &str = "gw|org";

fn client(url: &str) -> Client {
    nexus_client::install_tls();
    let mut options = nexus_client::ClientOptions::new(url);
    options.api_key = Some(KEY.into());
    options.retry = false;
    Client::new(options)
}

fn unreachable() -> StartError {
    StartError::Unreachable("Nexus can't be reached.".into())
}

async fn start(client: &Client, data: &Path, request: &LaunchRequest, error: StartError) -> Result<Launch, String> {
    let offline = OfflineStart {
        client,
        data,
        request,
        program: "/bin/claude".into(),
        env: HashMap::from([("PATH".into(), "/bin".into())]),
        configure: |launch: &mut Launch| {
            assert!(launch.local_run.is_some(), "the tools get the run's id");
            launch.session_mcp.app_servers.browser = true;
        },
    };
    after(Some(offline), error).await
}

/// A Gateway that fails every call, and the paths it was asked for.
async fn failing() -> (String, Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let (url, server) = fake_gateway(move |path, _| {
        seen.lock().expect("paths").push(path.to_owned());
        (503, json!({}))
    })
    .await;
    (url, asked, server)
}

#[tokio::test]
async fn the_agent_starts_with_no_nexus_key_and_keeps_the_local_tools() {
    let data = tempfile::tempdir().expect("data folder");
    plan_rule::remember(data.path(), SCOPE, true);
    let (url, asked, server) = failing().await;
    let launch = start(
        &client(&url),
        data.path(),
        &auto_request(Via::Subscription),
        unreachable(),
    )
    .await
    .expect("the agent starts");
    server.abort();
    assert!(launch.session_mcp.nexus_off && launch.session_mcp.app_servers.browser);
    assert!(launch.local_run.is_some());
    assert!(launch.nexus_session.is_none() && launch.subscription_usage.is_none());
    // Nexus chooses Auto's model: without it, the agent uses its own.
    assert!(!launch.spawn.args.iter().any(|arg| arg == "--model" || arg == "auto"));
    assert_eq!(launch.model, None);
    let whole = format!("{:?} {:?}", launch.spawn.args, launch.spawn.env);
    assert!(
        !whole.contains(KEY) && !whole.contains(&url),
        "the launch holds Nexus's address or key"
    );
    // A remembered yes does not wait for Nexus again.
    assert!(asked.lock().expect("paths").is_empty());
}

#[tokio::test]
async fn the_persons_own_key_starts_too() {
    let data = tempfile::tempdir().expect("data folder");
    plan_rule::remember(data.path(), SCOPE, true);
    let (url, _, server) = failing().await;
    let mut request = auto_request(Via::Subscription);
    request.required_payer = Some(BillingPayer::ApiKey);
    let launch = start(&client(&url), data.path(), &request, unreachable()).await;
    server.abort();
    assert!(launch.is_ok_and(|launch| launch.session_mcp.nexus_off));
}

#[tokio::test]
async fn a_rule_against_plans_and_an_unknown_rule_stop_the_start() {
    let (url, _, server) = failing().await;
    let client = client(&url);
    let request = auto_request(Via::Subscription);

    let data = tempfile::tempdir().expect("data folder");
    let unknown = start(&client, data.path(), &request, unreachable()).await;
    let unknown = unknown.expect_err("an unknown rule is not a yes");
    assert!(unknown.contains("does not know yet"), "{unknown}");
    assert!(!unknown.contains(&url), "{unknown}");

    plan_rule::remember(data.path(), SCOPE, false);
    let denied = start(&client, data.path(), &request, unreachable()).await;
    assert!(denied.is_err_and(|text| text.contains("does not allow")));
    server.abort();
}

#[tokio::test]
async fn only_the_tools_key_failed_and_the_rule_is_read_and_remembered() {
    for allowed in [true, false] {
        let data = tempfile::tempdir().expect("data folder");
        // The remembered answer is old. Nexus's own answer wins.
        plan_rule::remember(data.path(), SCOPE, false);
        let (url, server) = fake_gateway(move |path, _| match path {
            "/v1/orgs/settings" => (200, json!({ "agentSubscriptions": allowed })),
            _ => (500, json!({})),
        })
        .await;
        let request = auto_request(Via::Subscription);
        let launch = start(&client(&url), data.path(), &request, unreachable()).await;
        server.abort();
        assert_eq!(launch.is_ok(), allowed);
        assert_eq!(plan_rule::remembered(data.path(), SCOPE), Some(allowed));
    }
}

#[tokio::test]
async fn every_other_launch_stops_with_the_reason() {
    let data = tempfile::tempdir().expect("data folder");
    plan_rule::remember(data.path(), SCOPE, true);
    let (url, _, server) = failing().await;
    let client = client(&url);
    let plan = auto_request(Via::Subscription);
    let nexus = LaunchRequest {
        agent: SessionAgent::Nexus,
        ..auto_request(Via::Nexus)
    };
    for request in [auto_request(Via::Nexus), nexus] {
        let stopped = start(&client, data.path(), &request, unreachable()).await;
        assert_eq!(stopped, Err("Nexus can't be reached.".into()));
    }
    for error in [
        StartError::PlansOff("off".into()),
        StartError::Stopped("a wrong answer".into()),
    ] {
        let text = error.text().to_owned();
        assert_eq!(start(&client, data.path(), &plan, error).await, Err(text));
    }
    server.abort();
}
