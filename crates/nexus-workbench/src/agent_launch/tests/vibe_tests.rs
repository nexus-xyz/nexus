use super::*;

#[tokio::test]
async fn a_signed_in_vibe_run_opens_only_a_subscription_record() {
    use std::sync::{Arc, Mutex};
    nexus_client::install_tls();

    for (via, allowed) in [
        (Via::Subscription, true),
        (Via::Subscription, false),
        (Via::Nexus, true),
    ] {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        let (url, server) = fake_gateway(move |path, body| {
            seen.lock().expect("request log").push(path.to_owned());
            match path {
                "/v1/orgs/settings" => (200, json!({"agentSubscriptions":allowed})),
                "/v1/agents/sessions" => {
                    let body: Value = serde_json::from_str(body).expect("session record");
                    assert_eq!(body["agent"], "vibe");
                    assert_eq!(body["via"], "subscription");
                    assert_eq!(body["model"], "fake-model");
                    (200, json!({"id":"fixture-session"}))
                }
                _ => panic!("unexpected Gateway request {path}"),
            }
        })
        .await;
        let client = Client::new(nexus_client::ClientOptions::new(&url));
        let request = crate::LaunchRequest {
            agent: SessionAgent::Vibe,
            model: Some("fake-model".into()),
            args: Vec::new(),
            ..auto_request(via)
        };
        let result = open_session(
            &client,
            &request,
            Path::new("vibe"),
            HashMap::new(),
            None,
            None,
            &crate::provider::SessionFacts {
                usage_data: false,
                session_key_policy: SessionKeyPolicy::Local,
                limit: None,
            },
        )
        .await;
        let calls = calls.lock().expect("request log");
        match (via, allowed) {
            (Via::Subscription, true) => {
                assert_eq!(result.expect("subscription record").session_id, "fixture-session");
                assert_eq!(*calls, ["/v1/orgs/settings", "/v1/agents/sessions"]);
            }
            (Via::Subscription, false) => {
                assert!(result.is_err_and(|error| error.contains("organization does not allow")));
                assert_eq!(*calls, ["/v1/orgs/settings"]);
            }
            (Via::Nexus, _) => {
                assert!(result.is_err_and(|error| error.contains("runs only on")));
                assert!(calls.is_empty());
            }
        }
        server.abort();
    }
}

#[tokio::test]
async fn a_signed_out_nexus_user_can_prepare_a_vibe_subscription() {
    let request = local_request(SessionAgent::Vibe);
    let launch = local_subscription(
        SubscriptionAdmission::signed_out(),
        &request,
        PathBuf::from("vibe"),
        HashMap::from([
            ("MISTRAL_API_KEY".into(), "fixture".into()),
            ("VIBE_AUTH_MECHANISM".into(), "fixture".into()),
        ]),
        |_| {},
    )
    .await
    .expect("local Vibe launch");
    assert!(launch.local_run.is_some());
    assert!(launch.nexus_session.is_none());
    assert!(launch.spawn.args.is_empty());
    assert!(!launch.spawn.env.contains_key("MISTRAL_API_KEY"));
    assert!(!launch.spawn.env.contains_key("VIBE_AUTH_MECHANISM"));
}
