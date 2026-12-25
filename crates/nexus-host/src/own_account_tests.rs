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
    /// Whether it allows the service to keep whose the sign-in is.
    remembers: bool,
    reads: AtomicUsize,
    /// How often Gateway ended the sign-in.
    ended: AtomicUsize,
}

impl Store {
    fn at(gateway: &str) -> Arc<Store> {
        Arc::new(Store {
            gateway: gateway.into(),
            token: Some(TOKEN),
            allows: true,
            remembers: true,
            reads: AtomicUsize::new(0),
            ended: AtomicUsize::new(0),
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

    fn ended(&self, saved: &Saved) {
        assert_eq!(saved.token.as_str(), TOKEN);
        self.ended.fetch_add(1, Ordering::Relaxed);
    }

    fn may_remember(&self) -> bool {
        self.remembers
    }
}

fn folder() -> tempfile::TempDir {
    tempfile::tempdir().expect("folder")
}

/// What the service in the data folder `data` remembers.
fn memory(data: &tempfile::TempDir) -> Memory {
    Memory::at(data.path().join("own-org.json"))
}

fn saved(gateway: &str, token: &str) -> Saved {
    Saved {
        gateway: gateway.into(),
        token: token.to_string().into(),
    }
}

fn acme() -> Org {
    Org {
        id: "t_1".into(),
        slug: Some("acme".into()),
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
    let (server, data) = (local_service(true), folder());
    let store = Store::at(&url);
    try_sign_in(&server, store.clone(), memory(&data))
        .await
        .expect("signed in");

    assert_eq!(state(&server), (format!("{url}|acme"), true));
    assert!(server.local.as_ref().expect("service").own_account().is_own());
    assert_eq!(store.reads.load(Ordering::Relaxed), 1);
    let requests = requests.await.expect("requests");
    assert!(requests[0].0.starts_with("GET /v1/tenants/me "));
    assert_eq!(authorization(&requests[0].0), format!("Bearer {TOKEN}"));
}

#[tokio::test]
async fn signed_out_it_asks_gateway_nothing() {
    let (server, data) = (local_service(true), folder());
    let store = Arc::new(Store {
        gateway: "http://127.0.0.1:1".into(),
        token: None,
        allows: true,
        remembers: true,
        reads: AtomicUsize::new(0),
        ended: AtomicUsize::new(0),
    });
    try_sign_in(&server, store, memory(&data)).await.expect("nothing to do");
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
    let (server, data) = (local_service(true), folder());
    let store = Store::at(&url);
    tokio::time::timeout(
        Duration::from_secs(20),
        try_sign_in(&server, store.clone(), memory(&data)),
    )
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
    let (server, data) = (local_service(true), folder());
    let error = try_sign_in(&server, Store::at(&url), memory(&data))
        .await
        .expect_err("refused");
    assert!(!error.contains(TOKEN), "{error}");
    assert!(!state(&server).1);
    requests.await.expect("one request");
}

#[tokio::test]
async fn it_stays_out_of_an_organization_the_policy_does_not_allow() {
    let (url, _requests) = gateway_replies(1, |_, _| (200, tenant())).await;
    let (server, data) = (local_service(true), folder());
    let store = Arc::new(Store {
        gateway: url,
        token: Some(TOKEN),
        allows: false,
        remembers: true,
        reads: AtomicUsize::new(0),
        ended: AtomicUsize::new(0),
    });
    try_sign_in(&server, store, memory(&data))
        .await
        .expect_err("not allowed");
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
    let (server, data) = (Arc::new(local_service(true)), folder());
    let account = server.local.as_ref().expect("service").own_account();
    account.begins();
    let trying = nexus_task::spawn(sign_in(server.clone(), Store::at(&url), memory(&data)));
    tokio::time::timeout(Duration::from_secs(4), account.first_try())
        .await
        .expect("one try");
    assert!(account.trying() && account.waits());
    trying.abort();
}

/// `server` signs itself in, in the background, up to the moment it runs on what it remembers.
async fn signs_in_from_memory(
    server: &Arc<Server>,
    store: Arc<Store>,
    data: &tempfile::TempDir,
) -> tokio::task::JoinHandle<Result<(), String>> {
    let account = server.local.as_ref().expect("service").own_account();
    account.begins();
    let signs_in = nexus_task::spawn({
        let (server, memory) = (server.clone(), memory(data));
        async move { try_sign_in(&server, store, memory).await }
    });
    tokio::time::timeout(Duration::from_secs(4), account.first_try())
        .await
        .expect("no wait for Gateway");
    signs_in
}

/// A Gateway that answers nothing until the test lets it.
struct Held {
    url: String,
    /// It has the service's question.
    asked: Arc<tokio::sync::Notify>,
    go: std::sync::mpsc::Sender<()>,
}

async fn held_gateway(status: u16, answer: Value) -> Held {
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let asked = Arc::new(tokio::sync::Notify::new());
    let asks = asked.clone();
    let wait = std::sync::Mutex::new(wait);
    let (url, _requests) = gateway_replies(1, move |_, _| {
        asks.notify_one();
        let _ = wait.lock().expect("the wait").recv_timeout(Duration::from_secs(20));
        (status, answer.clone())
    })
    .await;
    Held { url, asked, go }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn it_runs_on_what_it_remembers_until_gateway_answers() {
    let Held { url, go, .. } = held_gateway(200, tenant()).await;
    let (server, data) = (Arc::new(local_service(true)), folder());
    memory(&data).keep(&saved(&url, TOKEN), &acme());
    let signs_in = signs_in_from_memory(&server, Store::at(&url), &data).await;
    let account = server.local.as_ref().expect("service").own_account();
    assert_eq!(state(&server), (format!("{url}|acme"), true));
    assert!(account.is_own() && account.is_remembered() && account.waits());

    go.send(()).expect("Gateway answers");
    signs_in.await.expect("the task").expect("signed in");
    assert_eq!(state(&server), (format!("{url}|acme"), true));
    assert!(account.is_own() && !account.is_remembered() && !account.waits());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn a_refusal_ends_what_it_remembers() {
    let coded = |code: &str| json!({ "error": { "message": "no", "type": "authentication_error", "code": code } });
    // Only Gateway's own word about this token ends the sign-in: the rest can pass.
    for (status, answer, ends) in [
        (401, coded("invalid_credential"), 1),
        (401, coded("missing_credential"), 0),
        (401, json!({}), 0),
        (403, coded("forbidden"), 0),
    ] {
        let Held { url, go, .. } = held_gateway(status, answer).await;
        let (server, data) = (Arc::new(local_service(true)), folder());
        memory(&data).keep(&saved(&url, TOKEN), &acme());
        let store = Store::at(&url);
        let signs_in = signs_in_from_memory(&server, store.clone(), &data).await;
        assert!(state(&server).1);

        go.send(()).expect("Gateway answers");
        signs_in.await.expect("the task").expect_err("refused");
        assert_eq!(state(&server), ("|".to_string(), false), "{status}");
        assert_eq!(store.ended.load(Ordering::Relaxed), ends, "{status}");
        assert_eq!(memory(&data).org_of(&saved(&url, TOKEN)), None);
    }
}

/// Gateway is away, too slow or broken, then it answers: the same sign-in goes on.
#[tokio::test]
async fn a_fault_of_the_network_or_of_gateway_ends_nothing() {
    let asked = AtomicUsize::new(0);
    let (url, requests) = gateway_replies(4, move |_, _| match asked.fetch_add(1, Ordering::Relaxed) {
        0 => (500, json!({ "error": { "code": "invalid_credential" } })),
        1 => (503, json!({})),
        2 => (429, json!({})),
        _ => (200, tenant()),
    })
    .await;
    let (server, data) = (local_service(true), folder());
    let store = Store::at(&url);
    try_sign_in(&server, store.clone(), memory(&data))
        .await
        .expect("signed in");
    assert!(state(&server).1);
    assert_eq!(store.ended.load(Ordering::Relaxed), 0);
    requests.await.expect("each request");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn gateways_new_answer_takes_the_place_of_the_remembered_one() {
    let renamed = json!({ "tenant": { "id": "t_1", "slug": "acme-labs" } });
    let Held { url, go, .. } = held_gateway(200, renamed).await;
    let (server, data) = (Arc::new(local_service(true)), folder());
    memory(&data).keep(&saved(&url, TOKEN), &acme());
    let signs_in = signs_in_from_memory(&server, Store::at(&url), &data).await;
    assert_eq!(state(&server).0, format!("{url}|acme"));

    go.send(()).expect("Gateway answers");
    signs_in.await.expect("the task").expect("signed in");
    assert_eq!(state(&server).0, format!("{url}|acme-labs"));
    let kept = memory(&data).org_of(&saved(&url, TOKEN)).expect("remembered");
    assert_eq!(kept.slug.as_deref(), Some("acme-labs"));
}

/// Gateway's late refusal of the service's own sign-in does not end the app's.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn an_apps_sign_in_takes_the_place_of_the_remembered_one() {
    let Held { url, asked, go } = held_gateway(401, json!({})).await;
    let (server, data) = (Arc::new(local_service(true)), folder());
    memory(&data).keep(&saved(&url, TOKEN), &acme());
    let signs_in = signs_in_from_memory(&server, Store::at(&url), &data).await;
    let app = body("https://gateway.test", "nxc_the_apps", "https://gateway.test|other");
    // Before the question, the service would not ask at all.
    asked.notified().await;
    server.sign_in(&app).expect("the app's");

    go.send(()).expect("Gateway answers");
    signs_in.await.expect("the task").expect_err("refused");
    assert_eq!(state(&server), ("https://gateway.test|other".to_string(), true));
}

#[test]
fn an_answer_belongs_to_one_sign_in_at_one_gateway() {
    let data = folder();
    let memory = memory(&data);
    memory.keep(&saved("https://gateway.test", TOKEN), &acme());
    assert_eq!(memory.org_of(&saved("https://gateway.test", TOKEN)), Some(acme()));
    assert_eq!(memory.org_of(&saved("https://gateway.test", "nxc_another")), None);
    assert_eq!(memory.org_of(&saved("https://other.test", TOKEN)), None);
    let file = std::fs::read_to_string(data.path().join("own-org.json")).expect("the file");
    assert!(!file.contains(TOKEN), "{file}");

    // Another account signs in: the first one's answer goes.
    memory.keep(&saved("https://gateway.test", "nxc_another"), &acme());
    assert_eq!(memory.org_of(&saved("https://gateway.test", TOKEN)), None);
}

#[tokio::test]
async fn where_the_policy_allows_no_local_copy_it_remembers_nothing() {
    let (url, _requests) = gateway_replies(1, |_, _| (200, tenant())).await;
    let (server, data) = (local_service(true), folder());
    memory(&data).keep(&saved(&url, TOKEN), &acme());
    let store = Arc::new(Store {
        gateway: url,
        token: Some(TOKEN),
        allows: true,
        remembers: false,
        reads: AtomicUsize::new(0),
        ended: AtomicUsize::new(0),
    });
    try_sign_in(&server, store, memory(&data)).await.expect("signed in");
    assert!(state(&server).1);
    assert!(!data.path().join("own-org.json").exists());
}
