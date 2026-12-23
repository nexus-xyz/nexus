use super::*;
use crate::server::tests::{local_hello, local_service};
use crate::test_http::{authorization, gateway_replies, gateway_replies_heads};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

const TOKEN: &str = "nxc_the_saved_one";

/// The app's store, as the binary's source reads it.
struct Store {
    gateway: String,
    token: Option<&'static str>,
    /// Whether this computer's policy allows the organization.
    allows: bool,
    reads: AtomicUsize,
}

impl Store {
    fn at(gateway: &str) -> Arc<Store> {
        Arc::new(Store {
            gateway: gateway.into(),
            token: Some(TOKEN),
            allows: true,
            reads: AtomicUsize::new(0),
        })
    }
}

impl Source for Store {
    fn saved(&self) -> Option<Saved> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        Some(Saved {
            gateway: self.gateway.clone(),
            token: self.token?.to_string().into(),
        })
    }

    fn sign_in(&self, saved: &Saved, org: &Org) -> Option<SignInBody> {
        self.allows
            .then(|| body(&saved.gateway, &saved.token, &org.scope(&saved.gateway)))
    }
}

fn body(gateway: &str, token: &str, scope: &str) -> SignInBody {
    serde_json::from_value(json!({ "gateway": gateway, "token": token, "scope": scope })).expect("a sign-in")
}

fn tenant() -> Value {
    json!({ "tenant": { "id": "t_1", "slug": "acme", "name": "Acme" } })
}

/// The scope the service's agents run in, and whether they have a Gateway sign-in.
fn state(server: &Server) -> (String, bool) {
    let host = server.local.as_ref().expect("the app's service");
    (host.scope(), host.client().is_some())
}

#[tokio::test]
async fn with_no_app_it_signs_in_with_what_the_app_saved() {
    let (url, requests) = gateway_replies_heads(1, |_, _| (200, tenant())).await;
    let server = local_service(true);
    let store = Store::at(&url);
    try_sign_in(&server, store.clone()).await.expect("signed in");

    assert_eq!(state(&server), (format!("{url}|acme"), true));
    assert!(server.local.as_ref().expect("service").own_account().is_own());
    assert_eq!(store.reads.load(Ordering::Relaxed), 1);
    let requests = requests.await.expect("requests");
    assert!(requests[0].0.starts_with("GET /v1/tenants/me "));
    assert_eq!(authorization(&requests[0].0), format!("Bearer {TOKEN}"));
}

#[tokio::test]
async fn signed_out_it_asks_gateway_nothing() {
    let server = local_service(true);
    let store = Arc::new(Store {
        gateway: "http://127.0.0.1:1".into(),
        token: None,
        allows: true,
        reads: AtomicUsize::new(0),
    });
    try_sign_in(&server, store).await.expect("nothing to do");
    assert!(!state(&server).1);
}

/// It reads the credential store once: a locked one would ask the person at each read.
#[tokio::test]
async fn it_tries_again_until_gateway_answers() {
    let tries = AtomicUsize::new(0);
    let (url, requests) = gateway_replies(2, move |_, _| match tries.fetch_add(1, Ordering::Relaxed) {
        0 => (500, json!({})),
        _ => (200, tenant()),
    })
    .await;
    let server = local_service(true);
    let store = Store::at(&url);
    tokio::time::timeout(Duration::from_secs(20), try_sign_in(&server, store.clone()))
        .await
        .expect("in time")
        .expect("signed in");
    assert!(state(&server).1);
    assert_eq!(store.reads.load(Ordering::Relaxed), 1);
    requests.await.expect("both requests");
}

#[tokio::test]
async fn a_refused_sign_in_is_not_tried_again_nor_named() {
    let (url, requests) = gateway_replies(1, |_, _| (401, json!({ "error": { "message": TOKEN } }))).await;
    let server = local_service(true);
    let error = try_sign_in(&server, Store::at(&url)).await.expect_err("refused");
    assert!(!error.contains(TOKEN), "{error}");
    assert!(!state(&server).1);
    requests.await.expect("one request");
}

#[tokio::test]
async fn it_stays_out_of_an_organization_the_policy_does_not_allow() {
    let (url, _requests) = gateway_replies(1, |_, _| (200, tenant())).await;
    let server = local_service(true);
    let store = Arc::new(Store {
        gateway: url,
        token: Some(TOKEN),
        allows: false,
        reads: AtomicUsize::new(0),
    });
    try_sign_in(&server, store).await.expect_err("not allowed");
    assert!(!state(&server).1);
}

#[tokio::test]
async fn an_apps_sign_in_wins_whichever_comes_first() {
    let app = body("https://gateway.test", "nxc_the_apps", "https://gateway.test|other");
    let own = body("https://gateway.test", TOKEN, "https://gateway.test|acme");
    let others = ("https://gateway.test|other".to_string(), true);

    let server = local_service(true);
    server.sign_in(&app).expect("the app's");
    server.sign_in_own(&own).expect("does nothing");
    assert_eq!(state(&server), others);

    let server = local_service(true);
    server.sign_in_own(&own).expect("its own");
    server.sign_in(&app).expect("the app's");
    assert_eq!(state(&server), others);
    assert!(!server.local.as_ref().expect("service").own_account().is_own());
}

#[tokio::test]
async fn an_app_that_works_signed_out_ends_it() {
    let server = local_service(true);
    let own = body("https://gateway.test", TOKEN, "https://gateway.test|acme");
    server.sign_in_own(&own).expect("its own");

    // The app reads its organization first: nothing changes until it knows it.
    local_hello(&server, crate::server::Peer::Local, true)
        .await
        .expect("hello");
    assert_eq!(state(&server), ("https://gateway.test|acme".to_string(), true));

    local_hello(&server, crate::server::Peer::Local, false)
        .await
        .expect("hello");
    assert_eq!(state(&server), ("|".to_string(), false), "the local workspace");
    server.sign_in_own(&own).expect("does nothing");
    assert!(!state(&server).1, "it does not come back");
}

/// A session started before the sign-in would belong to no organization.
#[tokio::test]
async fn a_client_waits_for_the_first_try_and_no_longer() {
    let own = body("https://gateway.test", TOKEN, "https://gateway.test|acme");
    let server = local_service(true);
    let account = server.local.as_ref().expect("service").own_account();
    let soon = Duration::from_millis(50);
    account.first_try().await;

    account.begins();
    assert!(tokio::time::timeout(soon, account.first_try()).await.is_err());
    server.sign_in_own(&own).expect("its own");
    account.first_try_ended();
    account.first_try().await;

    // An app that signs the service in ends the wait too.
    account.begins();
    server.sign_in(&own).expect("the app's");
    account.first_try().await;
}

/// With Gateway down, the service goes on trying, and a client gets to work. Gateway answers an error here: Windows
/// takes seconds to refuse a connection.
#[tokio::test]
async fn with_gateway_down_a_client_waits_for_one_try() {
    let (url, _requests) = gateway_replies(1, |_, _| (500, json!({}))).await;
    let server = Arc::new(local_service(true));
    let account = server.local.as_ref().expect("service").own_account();
    account.begins();
    let trying = nexus_task::spawn(sign_in(server.clone(), Store::at(&url)));
    tokio::time::timeout(Duration::from_secs(4), account.first_try())
        .await
        .expect("one try");
    assert!(account.trying() && account.waits());
    trying.abort();
}
