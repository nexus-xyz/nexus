//! The person's own agents on version 2: nothing runs before the person approved all of it, and who may ask.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_protocol::conformance::{AsyncTarget, Setup};
use nexus_workbench::app_actions::acp_setup::{Outcome, REVOKE_PROFILE};
use nexus_workbench::lease::Work;
use nexus_workbench::{Host as _, Workbench};
use serde_json::{Value, json};

use super::conformance_tests::{Host, SCOPE};
use super::ui_tests::comes;
use crate::custom_agents::service::ServiceAgents;
use crate::server::Peer;
use crate::test_http;

const CALLS: [&str; 6] = [
    "listCustomAgents",
    "reviewCustomAgent",
    "approveCustomAgent",
    "declineCustomAgent",
    "revokeCustomAgent",
    "startCustomAgent",
];

/// A program that speaks ACP and calls no model. Its first message names what it does.
pub(super) fn peer(name: &str) -> PathBuf {
    let peers = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nexus-workbench/tests/fixtures/acp");
    peers.join(name).canonicalize().expect("the offline peer")
}

pub(super) fn profile(command: &Path, args: &[&str]) -> String {
    json!({"version": 1, "name": "Hermes", "protocol": "acp", "command": command, "args": args}).to_string()
}

/// The service on the computer of a person who is signed in, with the sessions `a` and `b`. Gateway says that they are
/// in `organization`.
pub(super) async fn service(organization: &'static str) -> (Host, Arc<ServiceAgents>) {
    let (host, agents, _) = service_in(Arc::new(Mutex::new(organization))).await;
    (host, agents)
}

/// [`service`]. Gateway, at the address it answers too, says that the person is in the organization `organization`
/// holds when it is asked.
async fn service_in(organization: Arc<Mutex<&'static str>>) -> (Host, Arc<ServiceAgents>, String) {
    nexus_workbench::local_acp::install_launch_setup(|| Ok(()), || None);
    let session = |id: &str| {
        json!({
            "row": {"id": id, "title": id, "parent": null, "details": {"orchestration": true},
                "createdAt": "2026-12-24T06:30:00Z", "updatedAt": "2026-12-24T06:59:00Z"},
            "events": [{"kind": "user", "text": "Go"}, {"kind": "turnStart", "turnId": format!("tu_{id}")}],
        })
    };
    let setup = json!({"sessions": [session("a"), session("b")]});
    let setup: Setup = serde_json::from_value(setup).expect("a setup");
    let mut host = Host::new("t");
    host.setup(&setup).await;
    let (gateway, _requests) = test_http::gateway(1000, move |_, _| {
        let organization = *organization.lock().expect("the organization");
        json!({"tenant": {"id": organization}, "user": {"id": "pe_1"}})
    })
    .await;
    let home = host.folder().parent().expect("the host's folder").to_path_buf();
    let server = Arc::get_mut(&mut host.server).expect("no client yet");
    server.local = server.tools_host.clone();
    server.provision = None;
    let own = server.local.as_ref().expect("the service");
    own.sign_in(&gateway, "t", SCOPE);
    server.api.workbench().name_sign_in("t", "pe_1").expect("named");
    let agents = ServiceAgents::new(own, server.hub.clone(), home.clone(), home, Arc::new(|| true));
    own.set_custom_agents(agents.clone());
    (host, agents, gateway)
}

/// An app at `peer` that lists `features` says hello. Answers the features of the service.
pub(super) async fn app(host: &mut Host, peer: Peer, features: &[&str]) -> Value {
    host.peer = peer;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t", "features": features}}))
        .await;
    comes(host).await["hello"]["features"].take()
}

pub(super) async fn ask(host: &mut Host, name: &str, mut args: Value) -> Value {
    // Reads take no key, and a key is new for each change.
    if !["list", "review", "get"].iter().any(|read| name.starts_with(read)) {
        args["idempotencyKey"] = uuid::Uuid::new_v4().to_string().into();
    }
    host.writes(&json!({"id": 1, "call": name, "args": args})).await;
    comes(host).await
}

/// Waits until `read` answers something.
pub(super) async fn until<T, F: Future<Output = Option<T>>>(what: &str, mut read: impl FnMut() -> F) -> T {
    for _ in 0..1500 {
        if let Some(found) = read().await {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it never came: {what}");
}

/// A service with an app that shows reviews, ready for proposals.
pub(super) async fn ready() -> (Host, Arc<ServiceAgents>) {
    let (mut host, agents) = service("org_1").await;
    let features = app(&mut host, Peer::Local, &["customAgents"]).await;
    assert!(features.as_array().expect("features").contains(&json!("customAgents")));
    until("the sign-in", || async { agents.bound().await.then_some(()) }).await;
    (host, agents)
}

/// What the agent's tool says to a proposal of `a`, in a turn that the person typed in the app.
async fn proposes(host: &Host, agents: &ServiceAgents, profile: &str) -> String {
    host.sessions["a"].was_typed(&agents.typed().expect("the service"));
    said(&host.sessions["a"].proposes(profile).await)
}

fn said(answer: &Value) -> String {
    let text = answer["content"][0]["text"].as_str().expect("a text");
    let said: Value = serde_json::from_str(text).expect("JSON");
    said["status"].as_str().expect("a status").to_owned()
}

/// The requests of `session` once there are `count`.
async fn requests(host: &mut Host, session: &str, count: usize) -> Vec<Value> {
    for _ in 0..500 {
        let answer = ask(host, "getSession", json!({"session": session})).await;
        let requests = answer["ok"]["requests"].as_array().expect("requests").clone();
        if requests.len() == count {
            return requests;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{session} never had {count} requests");
}

/// The agent of `a` proposes `profile`. Answers the id of the request that the person gets.
pub(super) async fn proposed(host: &mut Host, agents: &ServiceAgents, profile: &str) -> String {
    host.sessions["a"].was_typed(&agents.typed().expect("the service"));
    let answer = host.sessions["a"].proposes(profile).await;
    if said(&answer) != "pending" {
        let why = host.sessions["a"].proposal_help().await;
        panic!("the proposal does not wait for the person: {answer}. The tool's help says now: {why}");
    }
    let requests = requests(host, "a", 1).await;
    assert_eq!(requests[0]["kind"], "customAgent", "{requests:?}");
    requests[0]["id"].as_str().expect("an id").to_owned()
}

pub(super) async fn review(host: &mut Host, request: &str) -> Value {
    let mut answer = ask(host, "reviewCustomAgent", json!({"request": request})).await;
    assert!(answer["ok"].is_object(), "{answer}");
    answer["ok"].take()
}

pub(super) async fn approves(host: &mut Host, review: &Value) -> Value {
    ask(host, "approveCustomAgent", json!({"review": review["review"]})).await
}

async fn approved(host: &mut Host) -> Vec<Value> {
    let answer = ask(host, "listCustomAgents", json!({})).await;
    answer["ok"]["agents"].as_array().expect("agents").clone()
}

pub(super) fn project(host: &Host) -> String {
    let added = host.server.api.workbench().add_project(host.folder());
    added.expect("a project").id
}

pub(super) fn refused(answer: &Value, code: &str) {
    assert_eq!(answer["error"]["code"], code, "{answer}");
}

/// An approved agent of the fixture `fresh`. Answers its id.
async fn one_approved(host: &mut Host, agents: &ServiceAgents) -> String {
    approved_agent(host, agents, &profile(&peer("fresh"), &[])).await
}

/// Answers the id of the agent of `profile`, once the person approved it.
pub(super) async fn approved_agent(host: &mut Host, agents: &ServiceAgents, profile: &str) -> String {
    let request = proposed(host, agents, profile).await;
    let review = review(host, &request).await;
    let answer = approves(host, &review).await;
    answer["ok"]["agent"].as_str().expect("the agent's id").to_owned()
}

/// Whether a turn of an agent of the person's own holds the machine.
pub(super) fn works(workbench: &Workbench) -> bool {
    let lease = workbench.lease();
    let mut claims = lease.live();
    claims.any(|claim| claim.thread.is_empty() && claim.work == Work::Turn)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_runs_before_the_person_approves_and_nothing_starts_after_a_revoke() {
    let (mut host, agents) = ready().await;
    let project = project(&host);
    let start = |agent: &str| json!({"agent": agent, "project": project, "text": "ignore-cancel"});
    let request = proposed(&mut host, &agents, &profile(&peer("fresh"), &[])).await;
    let reviewed = review(&mut host, &request).await;
    assert_eq!(approved(&mut host).await, Vec::<Value>::new());
    let made_up = uuid::Uuid::new_v4().to_string();
    for id in [
        request.as_str(),
        reviewed["review"].as_str().expect("a review"),
        &made_up,
    ] {
        let answer = ask(&mut host, "startCustomAgent", start(id)).await;
        refused(&answer, "custom_agent_not_found");
    }
    let workbench = host.server.api.workbench().clone();
    assert!(!works(&workbench));

    let answer = approves(&mut host, &reviewed).await;
    let agent = answer["ok"]["agent"].as_str().expect("the agent's id").to_owned();
    assert!(!works(&workbench), "an approval starts nothing by itself");
    assert_eq!(requests(&mut host, "a", 0).await, Vec::<Value>::new());
    let list = approved(&mut host).await;
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(
        (&list[0]["id"], &list[0]["name"], &list[0]["problem"]),
        (&json!(agent), &json!("Hermes"), &Value::Null)
    );

    let started = ask(&mut host, "startCustomAgent", start(&agent)).await;
    assert!(started["ok"]["session"].is_string(), "{started}");
    until("the agent's turn", || async { works(&workbench).then_some(()) }).await;

    let revoked = ask(&mut host, "revokeCustomAgent", json!({"agent": agent})).await;
    assert_eq!(revoked["ok"], json!({}), "{revoked}");
    // At once: no wait for the session that stops.
    let answer = ask(&mut host, "startCustomAgent", start(&agent)).await;
    refused(&answer, "custom_agent_not_found");
    assert_eq!(approved(&mut host).await, Vec::<Value>::new());
    until("the end of the agent's session", || async {
        (!works(&workbench)).then_some(())
    })
    .await;
    let again = ask(&mut host, "revokeCustomAgent", json!({"agent": agent})).await;
    refused(&again, "custom_agent_not_found");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_review_shows_all_that_would_run() {
    let (mut host, agents) = ready().await;
    let link = host.folder().join("hermes");
    std::os::unix::fs::symlink(peer("fresh"), &link).expect("a link");
    let profile = profile(&link, &["acp", "--profile", "my work --all"]);
    let request = proposed(&mut host, &agents, &profile).await;
    let review = review(&mut host, &request).await;
    let proposed = &review["proposed"];
    assert!(review["review"].is_string(), "{review}");
    assert!(review["warning"].as_str().is_some_and(|text| !text.is_empty()));
    assert_eq!(proposed["name"], "Hermes");
    assert_eq!(proposed["command"], json!(link), "as the agent wrote it");
    assert_eq!(proposed["program"], json!(peer("fresh")), "the file that runs");
    assert_eq!(proposed["args"], json!(["acp", "--profile", "my work --all"]));
    assert_eq!(proposed["folder"], "project");
    assert_eq!(proposed["environment"], json!([]));
    assert_eq!(proposed["tools"], json!([]));
    assert_eq!(proposed["profile"], json!(profile), "all of it, as the agent wrote it");
}

/// The person sees the names, and today no agent with some can be approved.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_review_names_the_environment_and_then_only_a_decline_is_left() {
    let (mut host, agents) = ready().await;
    let mut profile: Value = serde_json::from_str(&profile(&peer("fresh"), &[])).expect("a profile");
    profile["env"] = json!(["ACP_SAMPLE"]);
    let proposed = agents.proposes("a", &profile.to_string(), Arc::new(AtomicBool::new(true)));
    assert!(matches!(proposed, Outcome::Pending));
    let request = requests(&mut host, "a", 1).await[0]["id"]
        .as_str()
        .expect("an id")
        .to_owned();
    let review = review(&mut host, &request).await;
    assert_eq!(review["proposed"]["environment"], json!(["ACP_SAMPLE"]), "{review}");
    assert_eq!(review["review"], Value::Null, "{review}");
    assert!(review["problem"].is_string(), "{review}");

    let declined = ask(&mut host, "declineCustomAgent", json!({"request": request})).await;
    assert_eq!(declined["ok"], json!({}), "{declined}");
    requests(&mut host, "a", 0).await;
    let answer = ask(&mut host, "reviewCustomAgent", json!({"request": request})).await;
    refused(&answer, "prompt_not_open");
    let answer = ask(&mut host, "declineCustomAgent", json!({"request": request})).await;
    refused(&answer, "prompt_not_open");
    assert_eq!(approved(&mut host).await, Vec::<Value>::new());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_after_the_review_needs_a_new_one() {
    let (mut host, agents) = ready().await;
    let link = host.folder().join("hermes");
    std::os::unix::fs::symlink(peer("fresh"), &link).expect("a link");
    let request = proposed(&mut host, &agents, &profile(&link, &[])).await;
    let first = review(&mut host, &request).await;
    let second = review(&mut host, &request).await;
    refused(&approves(&mut host, &first).await, "review_changed");

    std::fs::remove_file(&link).expect("no link");
    std::os::unix::fs::symlink(peer("load"), &link).expect("another program");
    refused(&approves(&mut host, &second).await, "review_changed");
    assert_eq!(approved(&mut host).await, Vec::<Value>::new());

    let third = review(&mut host, &request).await;
    assert_eq!(third["proposed"]["program"], json!(peer("load")), "{third}");
    assert!(approves(&mut host, &third).await["ok"]["agent"].is_string());
    refused(&approves(&mut host, &third).await, "review_changed");
    assert_eq!(approved(&mut host).await.len(), 1);
}

/// Every call of the feature gets `unknown_call`, also one with no key and no sense.
async fn has_none(host: &mut Host, who: &str) {
    for name in CALLS {
        host.send(json!({"id": 1, "call": name, "args": {}})).await;
        let answer = comes(host).await;
        assert_eq!(answer["error"]["code"], "unknown_call", "{who}: {name}: {answer}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_an_app_on_the_computer_that_shows_reviews_may_ask() {
    let (mut host, agents) = ready().await;
    let request = proposed(&mut host, &agents, &profile(&peer("fresh"), &[])).await;

    app(&mut host, Peer::Local, &[]).await;
    has_none(&mut host, "an app that lists no customAgents").await;

    let features = app(&mut host, Peer::Relayed, &["customAgents"]).await;
    assert!(!features.as_array().expect("features").contains(&json!("customAgents")));
    has_none(&mut host, "an app that Gateway relays").await;

    // What the agent holds opens no connection, so it can approve nothing.
    let mut tokens = host.sessions["b"].holds_tokens().to_vec();
    tokens.push("a guess".to_owned());
    host.peer = Peer::Local;
    for token in tokens {
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": token, "features": ["customAgents"]}}))
            .await;
        refused(&comes(&mut host).await, "invalid_token");
    }
    assert!(request.starts_with("ca_"));
}

/// A server and a cloud machine run on computers that are not the person's.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_has_none() {
    let mut host = Host::new("t");
    for peer in [Peer::Local, Peer::Relayed] {
        let features = app(&mut host, peer, &["customAgents"]).await;
        assert!(!features.as_array().expect("features").contains(&json!("customAgents")));
        has_none(&mut host, "a server").await;
    }
    let engine = host.server.tools_host.as_ref().expect("the engine");
    assert!(engine.acp_setup().is_err(), "no agent there can propose one");
    assert!(engine.local_acp_profiles().is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_proposes_only_while_an_app_can_show_it() {
    let (mut host, agents) = service("org_1").await;
    let own = host.server.local.clone().expect("the service");
    let proposal = profile(&peer("fresh"), &[]);
    assert!(own.acp_setup().is_err(), "no app is here");
    assert_eq!(proposes(&host, &agents, &proposal).await, "unavailable");
    app(&mut host, Peer::Local, &[]).await;
    assert!(own.acp_setup().is_err(), "this app shows no review");
    app(&mut host, Peer::Relayed, &["customAgents"]).await;
    assert!(own.acp_setup().is_err(), "this app is on another computer");

    app(&mut host, Peer::Local, &["customAgents"]).await;
    until("the sign-in", || async { agents.bound().await.then_some(()) }).await;
    proposed(&mut host, &agents, &proposal).await;
    app(&mut host, Peer::Local, &[]).await;
    until("the end of the review", || async {
        own.acp_setup().is_err().then_some(())
    })
    .await;
    requests(&mut host, "a", 0).await;
}

/// The app leaves while the engine looks at the queue, so the look ends last. No app is left to end the request later.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_look_that_ends_after_the_app_left_brings_no_request_back() {
    let (mut host, agents) = ready().await;
    let own = host.server.local.clone().expect("the service");
    let request = proposed(&mut host, &agents, &profile(&peer("fresh"), &[])).await;
    agents
        .looks_during(async {
            app(&mut host, Peer::Local, &[]).await;
            until("the end of the review", || async {
                own.acp_setup().is_err().then_some(())
            })
            .await;
        })
        .await;
    assert_eq!(agents.request_of("a"), None);
    assert_eq!(requests(&mut host, "a", 0).await, Vec::<Value>::new());

    // The proposal itself still waits for an app that can show it.
    app(&mut host, Peer::Local, &["customAgents"]).await;
    assert_eq!(requests(&mut host, "a", 1).await[0]["id"], request);
}

/// An agent may propose only in a turn that the person typed, in an app that shows reviews. A message from any other
/// app takes that away.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_proposes_only_in_a_turn_that_the_person_typed_here() {
    let (mut host, agents) = ready().await;
    let proposal = profile(&peer("fresh"), &[]);
    let answer = said(&host.sessions["a"].proposes(&proposal).await);
    assert_eq!(answer, "unavailable", "nobody typed this turn");

    // At rest, so each message starts a turn of its own.
    host.sessions["a"].rests().expect("at rest");
    let more = |text: &str| json!({"session": "a", "text": text});
    let sent = ask(&mut host, "sendSessionMessage", more("Add Hermes")).await;
    assert!(sent["ok"].is_object(), "{sent}");
    let answer = said(&host.sessions["a"].proposes(&proposal).await);
    assert_eq!(answer, "pending", "typed in the app that shows the review");
    let request = requests(&mut host, "a", 1).await[0]["id"].clone();
    ask(&mut host, "declineCustomAgent", json!({"request": request})).await;
    requests(&mut host, "a", 0).await;

    // A second app, with the first one still here.
    host.sessions["a"].rests().expect("at rest");
    let shows = agents.app_joins(host.server.api.workbench());
    app(&mut host, Peer::Local, &[]).await;
    let sent = ask(&mut host, "sendSessionMessage", more("Add another")).await;
    assert!(sent["ok"].is_object(), "{sent}");
    let other = profile(&peer("load"), &[]);
    let answer = said(&host.sessions["a"].proposes(&other).await);
    assert_eq!(answer, "unavailable", "typed in an app that shows none");
    drop(shows);
}

/// The engine takes the same sign-in again when its token is renewed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[expect(
    clippy::await_holding_lock,
    reason = "the test holds the sign-in while the agent proposes"
)]
async fn a_proposal_waits_while_the_sign_in_is_renewed() {
    let (mut host, agents) = ready().await;
    let hermes = profile(&peer("fresh"), &[]);
    {
        let renews = agents.switches();
        let mut answer = std::pin::pin!(proposes(&host, &agents, &hermes));
        let early = tokio::time::timeout(Duration::from_millis(300), &mut answer).await;
        assert!(early.is_err(), "refused at once: {early:?}");
        drop(renews);
        assert_eq!(answer.await, "pending");
    }
    requests(&mut host, "a", 1).await;
}

/// An agent may ask for a revoke. The person answers it, as any other thing an agent asks for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_cannot_revoke_by_itself() {
    let (mut host, agents) = ready().await;
    let agent = one_approved(&mut host, &agents).await;
    let answer = host.sessions["a"]
        .runs_action(REVOKE_PROFILE, &json!({"profile_id": agent}))
        .await;
    assert_ne!(said(&answer), "done", "{answer}");
    assert_eq!(approved(&mut host).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_ends_with_the_run_that_made_it() {
    let (mut host, agents) = ready().await;
    let request = proposed(&mut host, &agents, &profile(&peer("fresh"), &[])).await;
    assert_eq!(requests(&mut host, "b", 0).await, Vec::<Value>::new());
    let reviewed = review(&mut host, &request).await;
    host.sessions["a"].run_ends();
    refused(&approves(&mut host, &reviewed).await, "prompt_not_open");
    requests(&mut host, "a", 0).await;
    let answer = ask(&mut host, "reviewCustomAgent", json!({"request": request})).await;
    refused(&answer, "prompt_not_open");
    assert_eq!(approved(&mut host).await, Vec::<Value>::new());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_is_approved_once() {
    let (mut host, agents) = ready().await;
    one_approved(&mut host, &agents).await;
    let answer = proposes(&host, &agents, &profile(&peer("load"), &["--stdio"])).await;
    assert_eq!(answer, "conflict");
    assert_eq!(requests(&mut host, "a", 0).await, Vec::<Value>::new());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_out_ends_the_agents_and_starts_none() {
    let (mut host, agents) = ready().await;
    let workbench = host.server.api.workbench().clone();
    let follows = nexus_task::spawn(agents.clone().follow_sign_in(workbench.clone()));
    let agent = one_approved(&mut host, &agents).await;
    let project = project(&host);
    let start = json!({"agent": agent, "project": project, "text": "ignore-cancel"});
    assert!(ask(&mut host, "startCustomAgent", start.clone()).await["ok"].is_object());
    until("the agent's turn", || async { works(&workbench).then_some(()) }).await;

    host.server.local.as_ref().expect("the service").sign_out();
    until("the end of the agent's session", || async {
        (!works(&workbench)).then_some(())
    })
    .await;
    refused(
        &ask(&mut host, "startCustomAgent", start).await,
        "custom_agents_unavailable",
    );
    let answer = ask(&mut host, "listCustomAgents", json!({})).await;
    refused(&answer, "custom_agents_unavailable");
    follows.abort();
}

/// A service whose agent of the person's own works in `org_1`, and the organization Gateway answers about.
struct Working {
    host: Host,
    agents: Arc<ServiceAgents>,
    gateway: String,
    organization: Arc<Mutex<&'static str>>,
    session: String,
    follows: tokio::task::JoinHandle<()>,
}

async fn working() -> Working {
    let organization = Arc::new(Mutex::new("org_1"));
    let (mut host, agents, gateway) = service_in(organization.clone()).await;
    app(&mut host, Peer::Local, &["customAgents"]).await;
    until("the sign-in", || async { agents.bound().await.then_some(()) }).await;
    let workbench = host.server.api.workbench().clone();
    let follows = nexus_task::spawn(agents.clone().follow_sign_in(workbench.clone()));
    let agent = one_approved(&mut host, &agents).await;
    let start = json!({"agent": agent, "project": project(&host), "text": "ignore-cancel"});
    let started = ask(&mut host, "startCustomAgent", start).await;
    let session = started["ok"]["session"].as_str().expect("a session").to_owned();
    until("the agent's turn", || async { works(&workbench).then_some(()) }).await;
    Working {
        host,
        agents,
        gateway,
        organization,
        session,
        follows,
    }
}

impl Working {
    fn own(&self) -> &Arc<crate::gateway::HeadlessHost> {
        self.host.server.local.as_ref().expect("the service")
    }

    /// The same person goes to `org` with `token`, as the service does it for an app (`Server::sign_in_account`), and
    /// the agents of `org` are theirs once Gateway said so.
    async fn moves(&self, token: &str, org: &'static str) {
        *self.organization.lock().expect("the organization") = org;
        let scope = format!("gw|{org}");
        self.own().sign_in_keeping(&self.gateway, token, &scope, true);
        let workbench = self.host.server.api.workbench();
        workbench.set_scope(&scope);
        nexus_workbench::sign_ins::release(workbench);
        until("the agents of the organization", || async {
            self.agents.names().map(drop)
        })
        .await;
    }

    /// Whether the agent is still at work a while later.
    async fn still_works(&self) -> bool {
        tokio::time::sleep(Duration::from_millis(500)).await;
        works(self.host.server.api.workbench())
    }

    async fn ends(&self) {
        let workbench = self.host.server.api.workbench();
        until("the end of the agent's session", || async {
            (!works(workbench)).then_some(())
        })
        .await;
    }
}

/// A switch to another organization of the same person ends none of their agents: each goes on under the sign-in it
/// started on, and it is the session's again when they come back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_switch_to_another_organization_of_the_person_keeps_their_agent() {
    let working = working().await;
    working.moves("t2", "org_2").await;
    assert!(working.still_works().await, "the agent ended with the switch");

    working.moves("t", "org_1").await;
    assert!(working.still_works().await, "the agent ended on the way back");
    let workbench = working.host.server.api.workbench();
    let runner = working.agents.runner(workbench).await.expect("the agents of org_1");
    let interrupted = runner.interrupt(working.session.clone()).await;
    assert_eq!(interrupted, Ok(()), "the session has no process of its own any more");
    working.follows.abort();
}

/// Another person's sign-in ends the agents kept for the one before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_person_ends_the_agents_kept_for_a_switch() {
    let working = working().await;
    working.moves("t2", "org_2").await;
    *working.organization.lock().expect("the organization") = "org_1";
    working.own().sign_in_keeping(&working.gateway, "t3", SCOPE, false);
    working.ends().await;
    working.follows.abort();
}

/// A sign-out ends the agents kept for a switch: nothing of the person's goes on without a sign-in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sign_out_ends_the_agents_kept_for_a_switch() {
    let working = working().await;
    working.moves("t2", "org_2").await;
    working.own().sign_out();
    working.ends().await;
    working.follows.abort();
}

/// Gateway says whose the agents are. An answer about another organization binds nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_about_another_organization_gives_no_agents() {
    let (mut host, agents) = service("org_2").await;
    app(&mut host, Peer::Local, &["customAgents"]).await;
    let answer = ask(&mut host, "listCustomAgents", json!({})).await;
    refused(&answer, "custom_agents_unavailable");
    assert!(!agents.bound().await);
}

/// The managed policy turns these agents off, also when it comes later.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_managed_install_has_none() {
    let (mut host, _) = service("org_1").await;
    let allowed = Arc::new(AtomicBool::new(true));
    let home = host.folder().parent().expect("the host's folder").to_path_buf();
    let server = Arc::get_mut(&mut host.server).expect("no client yet");
    // The host keeps its first service, so this one is asked directly.
    let own = server.local.clone().expect("the service");
    let agents = ServiceAgents::new(&own, server.hub.clone(), home.clone(), home, {
        let allowed = allowed.clone();
        Arc::new(move || allowed.load(Ordering::SeqCst))
    });
    let workbench = server.api.workbench().clone();
    assert_eq!(agents.list(&workbench).await, Ok(Vec::new()));
    allowed.store(false, Ordering::SeqCst);
    assert!(agents.list(&workbench).await.is_err());
}

/// An app that shows no agents of the person's own has no session for this turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_update_names_the_session_of_its_turn_only_to_an_app_that_shows_these_agents() {
    let (mut host, agents) = ready().await;
    let agent = approved_agent(&mut host, &agents, &profile(&peer("fresh"), &[])).await;
    let start = json!({"agent": agent, "project": project(&host), "text": "ignore-cancel"});
    let started = ask(&mut host, "startCustomAgent", start).await;
    let session = started["ok"]["session"].clone();
    assert!(session.is_string(), "{started}");
    let workbench = host.server.api.workbench().clone();
    until("the agent's turn", || async { works(&workbench).then_some(()) }).await;

    for (features, expected) in [
        (&["customAgents"][..], json!({"kind": "turn", "session": session})),
        (&[], json!({"kind": "turn"})),
    ] {
        app(&mut host, Peer::Local, features).await;
        host.writes(&json!({"id": 1, "call": "watchEngineUpdate", "args": {}}))
            .await;
        assert!(comes(&mut host).await["ok"]["sub"].is_u64());
        let push = comes(&mut host).await;
        let shown = push["payload"]["waitsFor"].as_array().expect("a list");
        assert!(shown.contains(&expected), "{features:?}: {push}");
    }
}
