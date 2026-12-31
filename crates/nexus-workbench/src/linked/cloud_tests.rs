use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::json;

use super::*;
use crate::event::{ThreadSummary, Usage};
use crate::linked::results::{ResultStatus, Wait, WaitMode};
use crate::store::Store;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

/// A Gateway that keeps each start, each message and each stop, and answers each session as `sessions` holds it.
#[derive(Default)]
struct FakeGateway {
    starts: Mutex<Vec<CloudStart>>,
    refuse: Mutex<Option<CloudRefusal>>,
    /// Loses the answer to the next start: Gateway makes the session, and the caller reads a failed connection.
    lose_answer: std::sync::atomic::AtomicBool,
    sessions: Mutex<std::collections::HashMap<String, CloudSession>>,
    /// Each session's machine history page, by thread.
    history: Mutex<std::collections::HashMap<String, Value>>,
    messages: Mutex<Vec<(String, String)>>,
    stops: Mutex<Vec<String>>,
}

impl FakeGateway {
    fn refused(&self) -> Option<CloudRefusal> {
        self.refuse.lock().expect("refuse").clone()
    }

    fn set(&self, id: &str, change: impl FnOnce(&mut CloudSession)) {
        let mut sessions = self.sessions.lock().expect("sessions");
        change(sessions.get_mut(id).expect("a session"));
    }
}

impl CloudSessions for Arc<FakeGateway> {
    fn start(&self, start: CloudStart) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        let this = self.clone();
        Box::pin(async move {
            if let Some(refusal) = this.refused() {
                return Err(refusal);
            }
            // A key that comes again answers its session when the whole start is the same, else it is refused.
            let made = this.starts.lock().expect("starts").clone();
            if let Some(at) = made
                .iter()
                .position(|made| made.idempotency_key == start.idempotency_key)
            {
                if made[at] == start {
                    return this.read(format!("cs_{}", at + 1)).await;
                }
                return Err(CloudRefusal {
                    status: 422,
                    code: Some("idempotency_key_reused".into()),
                    message: "This key went with another start".into(),
                });
            }
            let id = format!("cs_{}", this.starts.lock().expect("starts").len() + 1);
            this.starts.lock().expect("starts").push(start);
            let session = CloudSession {
                id: id.clone(),
                ..CloudSession::default()
            };
            this.sessions.lock().expect("sessions").insert(id, session.clone());
            if this.lose_answer.swap(false, std::sync::atomic::Ordering::SeqCst) {
                return Err(CloudRefusal {
                    status: 0,
                    code: None,
                    message: "connection closed".into(),
                });
            }
            Ok(session)
        })
    }

    fn read(&self, id: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        let this = self.clone();
        Box::pin(async move {
            this.sessions
                .lock()
                .expect("sessions")
                .get(&id)
                .cloned()
                .ok_or(CloudRefusal {
                    status: 404,
                    code: Some("not_found".into()),
                    message: "No such session".into(),
                })
        })
    }

    fn message(&self, id: String, text: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        let this = self.clone();
        Box::pin(async move {
            if let Some(refusal) = this.refused() {
                return Err(refusal);
            }
            this.messages.lock().expect("messages").push((id.clone(), text));
            this.read(id).await
        })
    }

    fn stop(&self, id: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        let this = self.clone();
        Box::pin(async move {
            this.stops.lock().expect("stops").push(id.clone());
            this.set(&id, |session| {
                if !session.state.ended() {
                    session.state = CloudState::Stopped;
                }
            });
            this.read(id).await
        })
    }

    fn history(&self, _machine: String, thread: String) -> BoxFuture<'static, Result<Value, CloudRefusal>> {
        let this = self.clone();
        Box::pin(async move {
            Ok(this
                .history
                .lock()
                .expect("history")
                .get(&thread)
                .cloned()
                .unwrap_or_else(|| json!({"enabled": true, "events": []})))
        })
    }
}

struct TestHost {
    gateway: Option<Arc<FakeGateway>>,
    /// The machine's own Gateway client, for the action relay: none unless a test sets it.
    relay: Option<nexus_client::Client>,
}

impl Host for TestHost {
    fn bots_gateway(&self) -> Option<nexus_client::Client> {
        self.relay.clone()
    }
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
        Box::pin(async { Err("no local agents in this test".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
    fn cloud_sessions(&self) -> Option<Arc<dyn CloudSessions>> {
        self.gateway
            .clone()
            .map(|gateway| Arc::new(gateway) as Arc<dyn CloudSessions>)
    }
}

struct Setup {
    workbench: Workbench,
    gateway: Arc<FakeGateway>,
    dir: std::path::PathBuf,
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A workbench with one project on GitHub `acme/site` and one parent session in it, `t_parent`, whose Nexus session
/// is `sessions`' last.
fn setup(name: &str, cloud: bool, sessions: &[&str], mode: &str) -> Setup {
    setup_with(name, cloud, sessions, mode, None)
}

fn setup_with(name: &str, cloud: bool, sessions: &[&str], mode: &str, relay: Option<nexus_client::Client>) -> Setup {
    let dir = std::env::temp_dir().join(format!("nexus-cloud-child-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project folder");
    for args in [
        &["init", "--quiet"][..],
        &["remote", "add", "origin", "https://github.com/Acme/Site.git"],
    ] {
        let status = crate::process::command("git")
            .args(args)
            .current_dir(&dir)
            .status()
            .expect("git");
        assert!(status.success());
    }
    let gateway = Arc::new(FakeGateway::default());
    let host = TestHost {
        gateway: cloud.then(|| gateway.clone()),
        relay,
    };
    let config = Config {
        scope: "gw|org".into(),
        ..Config::default()
    };
    let workbench = Workbench::new(Store::in_memory().expect("store"), Arc::new(host), config).expect("workbench");
    let project = workbench.add_project(&dir).expect("project");
    workbench.set_claude_trust(&project.id, true).expect("trusted");
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": "t_parent", "projectId": project.id, "title": "Lead", "agent": "claude", "model": null,
        "permissionMode": mode, "via": "nexus", "status": "idle", "costUsd": 0.0,
        "nexusSessions": sessions, "contextTokens": null, "contextWindow": null,
        "createdAt": 0, "updatedAt": 0, "archived": false, "orchestration": true,
    }))
    .expect("thread summary");
    let record = ThreadRecord {
        summary,
        native_id: "native_parent".into(),
        native_started: false,
        scope: "gw|org".into(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    };
    workbench.store().insert_thread(&record).expect("parent");
    Setup {
        workbench,
        gateway,
        dir,
    }
}

fn child(prompt: &str, key: Option<&str>) -> StartChild {
    StartChild {
        agent: SessionAgent::Codex,
        prompt: prompt.into(),
        title: None,
        model: Some("gpt-5".into()),
        effort: None,
        permission_mode: None,
        key: key.map(str::to_string),
        project: None,
        repo: None,
    }
}

async fn gateway_start(s: &Setup, start: StartChild) -> Result<CloudChild, OrchError> {
    match s
        .workbench
        .start_child_on("t_parent", start, ChildTransport::Gateway)
        .await?
    {
        ChildStart::Gateway(child) => Ok(child),
        ChildStart::Local(summary) => panic!("started locally: {}", summary.id),
    }
}

#[tokio::test]
async fn a_gateway_child_starts_as_a_cloud_session_under_its_parent() {
    let s = setup("start", true, &["ns_old", "ns_now"], "acceptEdits");
    let started = gateway_start(&s, child("Fix the login page.", Some("login")))
        .await
        .expect("started");
    let starts = s.gateway.starts.lock().expect("starts").clone();
    assert_eq!(starts.len(), 1);
    let start = &starts[0];
    assert_eq!(start.started_by, StartedBy::session("ns_now"));
    assert_eq!(start.repo.as_deref(), Some("acme/site"));
    assert_eq!(start.agent, "codex");
    assert_eq!(start.model.as_deref(), Some("gpt-5"));
    assert_eq!(start.prompt, "Fix the login page.");
    assert_eq!(start.title, "Fix the login page.");
    assert_eq!(start.idempotency_key, crate::linked::keyed_id("t_parent", "login"));
    assert_eq!(
        serde_json::to_value(start).expect("body"),
        json!({"repo": "acme/site", "agent": "codex", "model": "gpt-5", "prompt": "Fix the login page.",
               "title": "Fix the login page.", "idempotencyKey": start.idempotency_key,
               "startedBy": {"kind": "session", "id": "ns_now"}, "permissionMode": "acceptEdits"})
    );
    assert_eq!(started.id, "cs_1");
    assert_eq!((started.depth, started.agent), (1, SessionAgent::Codex));
    assert_eq!(
        s.workbench.cloud_children("t_parent").expect("children"),
        vec![started.clone()]
    );
    // The app's reader lists it too, to file it under its parent.
    assert_eq!(
        s.workbench.store().reader().cloud_children().expect("read"),
        vec![started.clone()]
    );
    // No local session: the child is only Gateway's.
    assert!(
        s.workbench
            .store()
            .children("t_parent")
            .expect("local children")
            .is_empty()
    );

    // A retry with the same key is the same child, and Gateway hears nothing more.
    let again = gateway_start(&s, child("Fix the login page.", Some("login")))
        .await
        .expect("retry");
    assert_eq!(again, started);
    assert_eq!(s.gateway.starts.lock().expect("starts").len(), 1);
}

/// Launches the parent again: each launch has a Nexus session of its own.
fn relaunch(s: &Setup, session: &str) {
    s.workbench
        .change("t_parent", |record| record.summary.nexus_sessions.push(session.into()))
        .expect("relaunched");
}

#[tokio::test]
async fn a_start_retried_after_a_relaunch_finds_the_child_it_made() {
    let s = setup("relaunch", true, &["ns_1"], "acceptEdits");
    s.gateway.lose_answer.store(true, std::sync::atomic::Ordering::SeqCst);
    gateway_start(&s, child("Fix the login page.", Some("login")))
        .await
        .expect_err("the answer is lost");
    assert!(s.workbench.cloud_children("t_parent").expect("children").is_empty());

    relaunch(&s, "ns_2");
    relaunch(&s, "ns_3");
    let found = gateway_start(&s, child("Fix the login page.", Some("login")))
        .await
        .expect("the child of the first try");
    assert_eq!(found.id, "cs_1");
    assert_eq!(s.gateway.starts.lock().expect("starts").len(), 1, "one child");
    assert_eq!(s.workbench.cloud_children("t_parent").expect("children"), vec![found]);
}

#[tokio::test]
async fn a_key_used_for_other_work_stays_refused_after_a_relaunch() {
    let s = setup("relaunch-other", true, &["ns_1"], "acceptEdits");
    s.gateway.lose_answer.store(true, std::sync::atomic::Ordering::SeqCst);
    gateway_start(&s, child("Fix the login page.", Some("work")))
        .await
        .expect_err("the answer is lost");
    relaunch(&s, "ns_2");
    let refused = gateway_start(&s, child("Write the docs.", Some("work")))
        .await
        .expect_err("another start");
    assert_eq!(refused.gateway_code.as_deref(), Some("idempotency_key_reused"));
    assert_eq!(s.gateway.starts.lock().expect("starts").len(), 1);
    assert!(s.workbench.cloud_children("t_parent").expect("children").is_empty());
}

#[tokio::test]
async fn the_local_transport_is_the_worktree_start() {
    let s = setup("local", true, &["ns_1"], "acceptEdits");
    let refused = s
        .workbench
        .start_child_on("t_parent", child("Build it.", None), ChildTransport::Local)
        .await
        .expect_err("no worktrees here");
    assert_eq!(refused.code, OrchCode::WorktreesUnavailable);
    assert!(s.gateway.starts.lock().expect("starts").is_empty());
}

#[tokio::test]
async fn a_gateway_refusal_keeps_its_code() {
    let s = setup("refused", true, &["ns_1"], "acceptEdits");
    *s.gateway.refuse.lock().expect("refuse") = Some(CloudRefusal {
        status: 409,
        code: Some("fan_out_limit".into()),
        message: "This session already has 8 subsessions running".into(),
    });
    let refused = gateway_start(&s, child("Build it.", None)).await.expect_err("refused");
    assert_eq!(refused.code, OrchCode::Failed);
    assert_eq!(refused.gateway_code.as_deref(), Some("fan_out_limit"));
    assert!(s.workbench.cloud_children("t_parent").expect("children").is_empty());
}

#[tokio::test]
async fn a_cloud_child_needs_cloud_sessions_and_a_parent_gateway_knows() {
    let s = setup("no-cloud", false, &["ns_1"], "acceptEdits");
    let refused = gateway_start(&s, child("Build it.", None)).await.expect_err("no cloud");
    assert_eq!((refused.code, refused.message.as_str()), (OrchCode::Failed, NO_CLOUD));

    let s = setup("no-session", true, &[], "acceptEdits");
    let refused = gateway_start(&s, child("Build it.", None))
        .await
        .expect_err("no session");
    assert_eq!(refused.message, NO_PARENT_SESSION);
    assert!(s.gateway.starts.lock().expect("starts").is_empty());
}

#[tokio::test]
async fn a_cloud_child_asks_for_its_mode_and_never_above_its_parents() {
    let s = setup("mode", true, &["ns_1"], "acceptEdits");
    for (asked, sent) in [
        (None, "acceptEdits"),
        (Some(PermissionMode::Default), "default"),
        (Some(PermissionMode::Auto), "acceptEdits"),
        (Some(PermissionMode::BypassPermissions), "acceptEdits"),
    ] {
        let key = format!("mode-{sent}-{}", asked.map_or("none", PermissionMode::as_str));
        let start = StartChild {
            permission_mode: asked,
            ..child("Build it.", Some(&key))
        };
        gateway_start(&s, start).await.expect("started");
        let body =
            serde_json::to_value(s.gateway.starts.lock().expect("starts").last().expect("a start")).expect("body");
        assert_eq!(body["permissionMode"], sent, "asked {asked:?}");
    }
}

#[test]
fn a_child_mode_is_the_lower_of_what_it_asks_and_the_ceiling() {
    use PermissionMode::*;
    assert_eq!(child_mode(None, Auto), Auto);
    assert_eq!(child_mode(Some(Plan), Auto), Plan);
    assert_eq!(child_mode(Some(BypassPermissions), Default), Default);
    assert_eq!(child_mode(Some(Auto), BypassPermissions), Auto);
}

#[tokio::test]
async fn a_cloud_child_keeps_the_parents_checks() {
    let s = setup("plan", true, &["ns_1"], "plan");
    let refused = gateway_start(&s, child("Build it.", None)).await.expect_err("plan");
    assert_eq!(refused.code, OrchCode::PlanMode);

    let s = setup("input", true, &["ns_1"], "acceptEdits");
    for bad in [
        child("  ", None),
        child("Build it.", Some("")),
        StartChild {
            title: Some("x".repeat(MAX_TITLE + 1)),
            ..child("Build it.", None)
        },
    ] {
        let refused = gateway_start(&s, bad).await.expect_err("bad input");
        assert_eq!(refused.code, OrchCode::BadInput, "{}", refused.message);
    }
    assert!(s.gateway.starts.lock().expect("starts").is_empty());
}

#[tokio::test]
async fn a_cloud_child_of_an_agent_off_for_subsessions_is_refused() {
    let s = setup("agent-off", true, &["ns_1"], "acceptEdits");
    {
        let mut config = s.workbench.inner.config.lock().expect("config");
        config.subsession_agents = config.subsession_agents.with(SessionAgent::Codex, false);
    }
    let refused = gateway_start(&s, child("Build it.", None))
        .await
        .expect_err("codex off");
    assert_eq!(refused.code, OrchCode::AgentNotAllowed);
    assert!(refused.message.contains("off for subsessions"), "{}", refused.message);
    assert!(s.gateway.starts.lock().expect("starts").is_empty());
}

#[tokio::test]
async fn a_cloud_child_follows_the_cross_agent_setting_as_a_local_child_does() {
    // Cross-agent subsessions off: a Claude parent starts only Claude children, with the local refusal's words.
    let s = setup("cross-agent-off", true, &["ns_1"], "acceptEdits");
    s.workbench.inner.config.lock().expect("config").cross_agent_off = true;
    let refused = gateway_start(&s, child("Build it.", None))
        .await
        .expect_err("cross-agent off");
    assert_eq!(refused.code, OrchCode::AgentNotAllowed);
    assert_eq!(
        refused.message,
        crate::linked::cross_agent_refusal(SessionAgent::Claude, "starts only {agent} subsessions")
    );
    assert!(s.gateway.starts.lock().expect("starts").is_empty());
    let own = StartChild {
        agent: SessionAgent::Claude,
        model: None,
        ..child("Build it.", None)
    };
    gateway_start(&s, own).await.expect("same agent");
    assert_eq!(s.gateway.starts.lock().expect("starts").len(), 1);
}

#[tokio::test]
async fn a_cloud_child_above_its_parents_mode_reads_gateways_refusal() {
    let (url, server) = crate::agent_launch::test_gateway::fake_gateway(|_, _| {
        (
            400,
            json!({"error": {"code": "permission_mode_above_parent", "message": "Above the parent",
                             "nexus": {"permissionMode": "default"}}}),
        )
    })
    .await;
    let sessions = GatewaySessions::new(nexus_client::Client::new(nexus_client::ClientOptions::new(&url)));
    let refused = sessions
        .start(CloudStart {
            repo: Some("acme/site".into()),
            agent: "codex".into(),
            model: None,
            prompt: "Build it.".into(),
            title: "T".into(),
            idempotency_key: "k1".into(),
            started_by: StartedBy::session("ns_1"),
            permission_mode: PermissionMode::Auto,
        })
        .await
        .expect_err("refused");
    let error = refusal_error(refused);
    assert_eq!(error.gateway_code.as_deref(), Some("permission_mode_above_parent"));
    assert_eq!(
        error.message,
        "A subsession can't run above its parent's permission mode. Choose a lower one."
    );
    server.abort();
}

/// Gateway takes a prompt of 100,000 characters, so a long one reaches it whole; only a longer one is refused here.
#[tokio::test]
async fn a_cloud_childs_prompt_is_as_long_as_gateway_takes() {
    let s = setup("long", true, &["ns_1"], "acceptEdits");
    gateway_start(&s, child(&"x".repeat(100_000), None))
        .await
        .expect("started");
    let sent = s
        .gateway
        .starts
        .lock()
        .expect("starts")
        .last()
        .expect("a start")
        .prompt
        .len();
    assert_eq!(sent, 100_000);
    let refused = gateway_start(&s, child(&"x".repeat(100_001), None))
        .await
        .expect_err("too long");
    assert_eq!(refused.code, OrchCode::BadInput);
}

/// A Gateway session id: `cs_` and 40 hex digits.
const ID: &str = "cs_abcabcabcabcabcabcabcabcabcabcabcabcabca";

#[tokio::test]
async fn gateway_sessions_post_the_start_and_read_a_refusal() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let (url, server) = crate::agent_launch::test_gateway::fake_gateway(move |path, body| {
        log.lock().expect("log").push((path.to_string(), body.to_string()));
        match path {
            "/v1/sessions" if body.contains("\"full\"") => (
                409,
                json!({"error": {"code": "depth_limit", "message": "Too deep", "nexus": {"limit": 4}}}),
            ),
            "/v1/sessions" => (
                201,
                json!({"id": ID, "state": "starting", "title": "T", "error": null, "threadId": null,
                       "repo": "acme/site", "agent": "codex"}),
            ),
            "/v1/sessions/cs_abcabcabcabcabcabcabcabcabcabcabcabcabca" => {
                (200, json!({"id": ID, "state": "running", "threadId": "t_1"}))
            }
            _ => (404, json!({"error": {"code": "not_found", "message": "No"}})),
        }
    })
    .await;
    let sessions = GatewaySessions::new(nexus_client::Client::new(nexus_client::ClientOptions::new(&url)));
    let start = CloudStart {
        repo: Some("acme/site".into()),
        agent: "codex".into(),
        model: None,
        prompt: "Build it.".into(),
        title: "T".into(),
        idempotency_key: "k1".into(),
        started_by: StartedBy::session("ns_1"),
        permission_mode: PermissionMode::AcceptEdits,
    };
    let session = sessions.start(start.clone()).await.expect("started");
    assert_eq!((session.id.as_str(), session.state), (ID, CloudState::Starting));
    let (path, body) = seen.lock().expect("log")[0].clone();
    assert_eq!(path, "/v1/sessions");
    assert_eq!(
        serde_json::from_str::<Value>(&body).expect("json"),
        serde_json::to_value(&start).expect("start")
    );
    let read = sessions.read(ID.into()).await.expect("read");
    assert_eq!(
        (read.state, read.thread_id.as_deref()),
        (CloudState::Running, Some("t_1"))
    );

    let refused = sessions
        .start(CloudStart {
            idempotency_key: "full".into(),
            ..start
        })
        .await
        .expect_err("refused");
    assert_eq!(refused.status, 409);
    assert_eq!(refused.code.as_deref(), Some("depth_limit"));
    let error = refusal_error(refused);
    assert_eq!(error.gateway_code.as_deref(), Some("depth_limit"));
    assert_eq!(
        error.message,
        "This session can't start more nested subsessions. Continue the work here."
    );
    server.abort();
}

fn turn_end(seq: i64, text: &str) -> Vec<Value> {
    vec![
        json!({"seq": seq - 2, "at": 0, "body": json!({"kind": "turnStart", "turnId": format!("t{seq}")}).to_string()}),
        json!({"seq": seq - 1, "at": 0, "body": json!({"kind": "text", "id": "x", "text": text, "parent": null}).to_string()}),
        json!({"seq": seq, "at": 0, "body": json!({"kind": "turnEnd", "turnId": format!("t{seq}"), "status": "completed",
            "costUsd": null, "durationMs": 1, "error": null}).to_string()}),
    ]
}

/// A cloud child whose agent started on `t_cloud`, on machine `cm_1`.
async fn running_child(s: &Setup) -> CloudChild {
    let child = gateway_start(s, child("Build it.", Some("build")))
        .await
        .expect("started");
    s.gateway.set(&child.id, |session| {
        session.state = CloudState::Running;
        session.thread_id = Some("t_cloud".into());
        session.machine = Some(json!({ "id": "cm_1" }));
    });
    child
}

fn tool_text(answer: &Value) -> Value {
    serde_json::from_str(answer["content"][0]["text"].as_str().unwrap_or_default()).unwrap_or(Value::Null)
}

async fn tool(s: &Setup, name: &str, args: Value) -> Value {
    match crate::orchestra::tools::call(&s.workbench, "t_parent", name, Some(&args), None).await {
        Some(crate::orchestra::tools::Call::Now(answer)) => answer,
        _ => panic!("{name} did not answer now"),
    }
}

#[tokio::test]
async fn message_list_wait_and_stop_reach_a_cloud_child() {
    let s = setup("ops", true, &["ns_1"], "acceptEdits");
    let child = running_child(&s).await;

    // list_sessions: the cloud child is listed, at work, with no result yet.
    let listed = tool_text(&tool(&s, "list_sessions", json!({})).await);
    let row = &listed["sessions"][0];
    assert_eq!(
        (
            row["session_id"].as_str(),
            row["status"].as_str(),
            row["location"].as_str()
        ),
        (Some("cs_1"), Some("running"), Some("cloud"))
    );
    assert_eq!(row["has_result"], false);

    // wait_sessions with no turn yet: it times out with the child still running.
    let wait = Wait {
        session_ids: Some(vec![child.id.clone()]),
        timeout: Duration::from_secs(1),
        mode: WaitMode::All,
    };
    let answer = s
        .workbench
        .wait_with_cloud("t_parent", wait.clone())
        .await
        .expect("wait");
    assert!(answer.timed_out && answer.results.is_empty(), "{answer:?}");
    assert_eq!(answer.running[0].session_id, "cs_1");

    // Its turn ends: the wait answers with its last text, once.
    s.gateway.history.lock().expect("history").insert(
        "t_cloud".into(),
        json!({"enabled": true, "events": turn_end(3, "Built. Tests: 2 passed")}),
    );
    let listed = tool_text(&tool(&s, "list_sessions", json!({})).await);
    assert_eq!(
        (
            listed["sessions"][0]["status"].as_str(),
            listed["sessions"][0]["has_result"].as_bool()
        ),
        (Some("idle"), Some(true))
    );
    let answer = s
        .workbench
        .wait_with_cloud("t_parent", wait.clone())
        .await
        .expect("wait");
    assert!(!answer.timed_out, "{answer:?}");
    assert_eq!(answer.results.len(), 1);
    let result = &answer.results[0];
    assert_eq!(
        (
            result.session_id.as_str(),
            result.status,
            result.last_message.as_str(),
            result.seq
        ),
        ("cs_1", ResultStatus::Completed, "Built. Tests: 2 passed", 3)
    );
    assert!(answer.text().contains("<nexus-session-result session=\"cs_1\""));
    // The agent reads the answer: its receipt confirms the result.
    s.workbench.tool_result_logged("t_parent", &answer.text());
    let again = s
        .workbench
        .wait_with_cloud("t_parent", wait.clone())
        .await
        .expect("wait");
    assert!(
        again.results.is_empty() && again.running.is_empty() && !again.timed_out,
        "{again:?}"
    );

    // message_session: Gateway queues it, with the parent named.
    let sent = tool(
        &s,
        "message_session",
        json!({"session_id": "cs_1", "text": "Now add a test."}),
    )
    .await;
    assert_eq!(sent["isError"], false, "{sent}");
    assert_eq!(tool_text(&sent)["status"], "queued");
    let messages = s.gateway.messages.lock().expect("messages").clone();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].0, "cs_1");
    assert!(
        messages[0]
            .1
            .starts_with("Message from the session that started you, \"Lead\".")
    );
    assert!(messages[0].1.ends_with("Now add a test."));

    // stop_session: Gateway stops it; the wait then reports its end once.
    let stopped = tool(&s, "stop_session", json!({"session_id": "cs_1"})).await;
    assert_eq!(
        tool_text(&stopped),
        json!({"session_id": "cs_1", "status": "stopped", "was_running": true})
    );
    assert_eq!(s.gateway.stops.lock().expect("stops").clone(), ["cs_1"]);
    let ended = s
        .workbench
        .wait_with_cloud("t_parent", wait.clone())
        .await
        .expect("wait");
    assert_eq!(ended.results.len(), 1, "{ended:?}");
    assert_eq!(ended.results[0].status, ResultStatus::Stopped);
    s.workbench.tool_result_logged("t_parent", &ended.text());
    let quiet = s.workbench.wait_with_cloud("t_parent", wait).await.expect("wait");
    assert!(quiet.results.is_empty() && quiet.running.is_empty(), "{quiet:?}");
    let listed = tool_text(&tool(&s, "list_sessions", json!({})).await);
    assert_eq!(listed["sessions"][0]["status"], "interrupted");
}

#[tokio::test]
async fn a_gateway_refusal_is_a_tool_result_with_its_code() {
    let s = setup("tool-refusal", true, &["ns_1"], "acceptEdits");
    running_child(&s).await;
    *s.gateway.refuse.lock().expect("refuse") = Some(CloudRefusal {
        status: 409,
        code: Some("session_ended".into()),
        message: "The session stopped".into(),
    });
    let refused = tool(&s, "message_session", json!({"session_id": "cs_1", "text": "More."})).await;
    assert_eq!(refused["isError"], true);
    assert_eq!(
        tool_text(&refused),
        json!({"code": "session_ended", "message": "The session stopped"})
    );
    // A local refusal keeps the workbench's code.
    let local = crate::orchestra::tools::result(Err(OrchError::new(OrchCode::Busy, "busy")));
    assert_eq!(tool_text(&local)["code"], "busy");
}

#[tokio::test]
async fn a_cloud_wait_names_only_its_own_children() {
    let s = setup("not-yours", true, &["ns_1"], "acceptEdits");
    running_child(&s).await;
    let wait = Wait {
        session_ids: Some(vec!["cs_1".into(), "cs_other".into()]),
        timeout: Duration::from_secs(1),
        mode: WaitMode::Any,
    };
    // cs_other is no cloud child: the local wait refuses it.
    let refused = s
        .workbench
        .wait_with_cloud("t_parent", wait)
        .await
        .expect_err("not yours");
    assert_eq!(refused.code, OrchCode::NotYourSession);
    let refused = s
        .workbench
        .message_cloud_child("t_parent", "cs_other", "Hi")
        .await
        .expect_err("not yours");
    assert_eq!(refused.code, OrchCode::NotYourSession);
}

fn finish_turn(s: &Setup, text: &str) {
    s.gateway
        .history
        .lock()
        .expect("history")
        .insert("t_cloud".into(), json!({"enabled": true, "events": turn_end(3, text)}));
}

fn wait_for(ids: &[&str], mode: WaitMode, secs: u64) -> Wait {
    Wait {
        session_ids: Some(ids.iter().map(|id| id.to_string()).collect()),
        timeout: Duration::from_secs(secs),
        mode,
    }
}

#[tokio::test]
async fn a_failed_mixed_wait_leaves_the_cloud_result_for_the_next_wait() {
    for mode in [WaitMode::All, WaitMode::Any] {
        let s = setup(&format!("failed-mixed-wait-{mode:?}"), true, &["ns_1"], "acceptEdits");
        running_child(&s).await;
        finish_turn(&s, "Built.");
        // The cloud wait reads cs_1's result; the local wait refuses cs_other.
        let refused = s
            .workbench
            .wait_with_cloud("t_parent", wait_for(&["cs_1", "cs_other"], mode, 1))
            .await
            .expect_err("not yours");
        assert_eq!(refused.code, OrchCode::NotYourSession);
        let answer = s
            .workbench
            .wait_with_cloud("t_parent", wait_for(&["cs_1"], mode, 1))
            .await
            .expect("wait");
        assert_eq!(answer.results.len(), 1, "{mode:?}: {answer:?}");
        assert_eq!(answer.results[0].last_message, "Built.");
    }
}

/// A cloud result stays unread until the tool result that holds its answer comes back. An interrupt or the end of the
/// parent's process before that puts it back, so the next wait answers with it again.
#[tokio::test]
async fn a_cloud_result_comes_back_until_its_answer_is_confirmed() {
    for mode in [WaitMode::All, WaitMode::Any] {
        let s = setup(&format!("unconfirmed-{mode:?}"), true, &["ns_1"], "acceptEdits");
        running_child(&s).await;
        finish_turn(&s, "Built.");
        let wait = wait_for(&["cs_1"], mode, 1);
        let first = s
            .workbench
            .wait_with_cloud("t_parent", wait.clone())
            .await
            .expect("wait");
        assert_eq!(first.results.len(), 1, "{mode:?}: {first:?}");

        // The person interrupts before the agent reads it.
        s.workbench.cut_wait("t_parent");
        let second = s
            .workbench
            .wait_with_cloud("t_parent", wait.clone())
            .await
            .expect("wait");
        assert_eq!(second.results.len(), 1, "{mode:?}: {second:?}");

        // The agent's process ends before it reads it.
        s.workbench.cut_ways("t_parent");
        let third = s
            .workbench
            .wait_with_cloud("t_parent", wait.clone())
            .await
            .expect("wait");
        assert_eq!(third.results.len(), 1, "{mode:?}: {third:?}");

        // An older answer confirms nothing; the last one does.
        s.workbench.tool_result_logged("t_parent", &first.text());
        assert!(s.workbench.awaits_receipt("t_parent"), "{mode:?}");
        s.workbench.tool_result_logged("t_parent", &third.text());
        let read = s.workbench.cloud_children("t_parent").expect("children");
        assert_eq!(read[0].delivered_seq, 3, "{mode:?}");
        let quiet = s
            .workbench
            .wait_with_cloud("t_parent", wait_for(&["cs_1"], WaitMode::All, 1))
            .await
            .expect("wait");
        assert!(quiet.results.is_empty(), "{mode:?}: {quiet:?}");
    }
}

/// Gateway only queues a message, so the child's last turn is still the old one for a while. A wait then waits for the
/// answer, whether the parent had read that turn before it wrote or not.
#[tokio::test]
async fn a_wait_after_a_message_waits_for_the_answer_to_it() {
    for read_first in [true, false] {
        let s = setup(&format!("follow-up-{read_first}"), true, &["ns_1"], "acceptEdits");
        running_child(&s).await;
        finish_turn(&s, "Built.");
        let read = async || {
            let answer = s
                .workbench
                .wait_with_cloud("t_parent", wait_for(&["cs_1"], WaitMode::All, 1))
                .await
                .expect("wait");
            s.workbench.tool_result_logged("t_parent", &answer.text());
            answer
        };
        if read_first {
            assert_eq!(read().await.results.len(), 1);
        }
        s.workbench
            .message_cloud_child("t_parent", "cs_1", "Now add a test.")
            .await
            .expect("sent");
        if !read_first {
            assert_eq!(read().await.results[0].last_message, "Built.");
        }

        let early = read().await;
        assert!(early.timed_out && early.results.is_empty(), "{read_first}: {early:?}");
        assert_eq!(early.running[0].session_id, "cs_1", "{read_first}");
        let listed = tool_text(&tool(&s, "list_sessions", json!({})).await);
        assert_eq!(listed["sessions"][0]["status"], "running", "{read_first}");

        let page = json!({"enabled": true, "events": turn_end(7, "Test added.")});
        s.gateway
            .history
            .lock()
            .expect("history")
            .insert("t_cloud".into(), page);
        assert_eq!(read().await.results[0].last_message, "Test added.", "{read_first}");
        let quiet = read().await;
        assert!(
            quiet.results.is_empty() && quiet.running.is_empty(),
            "{read_first}: {quiet:?}"
        );
    }
}

fn limit_idle_waits(s: &Setup) {
    s.workbench.set_orchestration_limits(crate::Limits {
        max_idle_waits: Some(2),
        ..crate::Limits::loop_guard()
    });
}

/// Waits on cloud children alone were never counted, so a parent could repeat them for ever.
#[tokio::test]
async fn empty_waits_on_an_idle_cloud_child_pause_the_tree() {
    let s = setup("idle-waits", true, &["ns_1"], "acceptEdits");
    limit_idle_waits(&s);
    running_child(&s).await;
    finish_turn(&s, "Built.");
    let wait = async || {
        let wait = wait_for(&["cs_1"], WaitMode::All, 1);
        let answer = s.workbench.wait_with_cloud("t_parent", wait).await.expect("wait");
        s.workbench.tool_result_logged("t_parent", &answer.text());
        answer.results.len()
    };
    assert_eq!(wait().await, 1);
    assert_eq!(wait().await, 0);
    assert!(!s.workbench.tree_paused("t_parent"), "one empty wait");
    assert_eq!(wait().await, 0);
    assert!(s.workbench.tree_paused("t_parent"), "two in a row");
}

struct Silent;

impl crate::driver::Protocol for Silent {
    fn open(&mut self) -> Vec<crate::driver::Out> {
        vec![]
    }
    fn say_with_seq(&mut self, _: crate::driver::Say, _: Option<i64>) -> Vec<crate::driver::Out> {
        vec![]
    }
    fn read(&mut self, _: &str) -> Vec<crate::driver::Out> {
        vec![]
    }
}

/// A local child that is done was counted alone, so the tree paused while a cloud child worked. An `any` wait also
/// answered at once and left the cloud child out.
#[tokio::test(start_paused = true)]
async fn a_working_cloud_child_beside_a_finished_local_one_is_no_loop() {
    for mode in [WaitMode::All, WaitMode::Any] {
        let s = setup(&format!("mixed-waits-{mode:?}"), true, &["ns_1"], "acceptEdits");
        limit_idle_waits(&s);
        running_child(&s).await;
        let mut local = s.workbench.reader().thread("t_parent").expect("read").expect("parent");
        local.summary.id = "t_local".into();
        local.summary.parent_thread_id = Some("t_parent".into());
        local.native_id = "native_local".into();
        local.summary.nexus_sessions.clear();
        s.workbench.store().insert_thread(&local).expect("local child");
        // The parent is in a turn: only then can it wait.
        let (live, _input) = crate::test_live::test_live(Silent);
        live.state().spawned = true;
        s.workbench
            .inner
            .live
            .lock()
            .expect("live registry")
            .insert("t_parent".into(), live.clone());
        let cause = crate::steered_notices::TurnCause::Ordinary;
        let began = s.workbench.begin_turn("t_parent", &live, false, None, true, cause);
        assert!(began.expect("a turn"));

        let wait = async || {
            let wait = wait_for(&["cs_1", "t_local"], mode, 1);
            let answer = s.workbench.wait_with_cloud("t_parent", wait).await.expect("wait");
            s.workbench.tool_result_logged("t_parent", &answer.text());
            answer
        };
        let history = |events: Vec<Value>| {
            let page = json!({"enabled": true, "events": events});
            s.gateway
                .history
                .lock()
                .expect("history")
                .insert("t_cloud".into(), page);
        };
        for seq in 1..=4 {
            let body = json!({"kind": "text", "id": "x", "text": "At work", "parent": null}).to_string();
            history(vec![json!({"seq": seq, "at": 0, "body": body})]);
            let answer = wait().await;
            assert!(answer.timed_out, "{mode:?}: {answer:?}");
            assert_eq!(answer.running[0].session_id, "cs_1", "{mode:?}");
            assert!(!s.workbench.tree_paused("t_parent"), "{mode:?}: it works");
        }

        history(turn_end(9, "Built."));
        assert_eq!(wait().await.results.len(), 1, "{mode:?}");
        for _ in 0..2 {
            let answer = wait().await;
            assert!(answer.running.is_empty() && !answer.timed_out, "{mode:?}: {answer:?}");
        }
        assert!(s.workbench.tree_paused("t_parent"), "{mode:?}: nothing is at work");
    }
}

/// A newer wait replaces the one before it: of two waits at once, only the newer answers with the result.
#[tokio::test]
async fn of_two_concurrent_cloud_waits_only_the_newer_answers_with_the_result() {
    let s = setup("concurrent", true, &["ns_1"], "acceptEdits");
    running_child(&s).await;
    let wait = wait_for(&["cs_1"], WaitMode::Any, 10);
    let older = s.workbench.wait_with_cloud("t_parent", wait.clone());
    let newer = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        s.workbench.wait_with_cloud("t_parent", wait.clone()).await
    };
    // The turn ends once both waits are open.
    let ends = async {
        tokio::time::sleep(Duration::from_millis(400)).await;
        finish_turn(&s, "Built.");
    };
    let (older, newer, ()) = tokio::join!(older, newer, ends);
    let (older, newer) = (older.expect("older"), newer.expect("newer"));
    assert!(older.superseded && older.results.is_empty(), "{older:?}");
    assert_eq!(newer.results.len(), 1, "{newer:?}");
    s.workbench.tool_result_logged("t_parent", &newer.text());
    assert_eq!(
        s.workbench.cloud_children("t_parent").expect("children")[0].delivered_seq,
        3
    );
}

/// An agent stops a cloud child and never archives one: the archive deletes the conversation.
#[tokio::test]
async fn archive_session_refuses_a_cloud_child_and_its_conversation_stays() {
    let s = setup("archive", true, &["ns_1"], "acceptEdits");
    running_child(&s).await;
    s.gateway.history.lock().expect("history").insert(
        "t_cloud".into(),
        json!({"enabled": true, "events": turn_end(3, "The build is green.")}),
    );

    let refused = tool(&s, "archive_session", json!({"session_id": "cs_1"})).await;
    assert_eq!(refused["isError"], true, "{refused}");
    assert_eq!(tool_text(&refused), json!({"code": "failed", "message": NO_ARCHIVE}));
    assert!(NO_ARCHIVE.contains("stop_session"), "it says what to do");
    assert!(s.gateway.stops.lock().expect("stops").is_empty(), "nothing changed");
    assert_eq!(s.workbench.cloud_children("t_parent").expect("children").len(), 1);

    // What the refusal says to do ends the session, and what it said is still there to read.
    let stopped = tool(&s, "stop_session", json!({"session_id": "cs_1"})).await;
    assert_ne!(stopped["isError"], true, "{stopped}");
    assert_eq!(s.gateway.stops.lock().expect("stops").clone(), ["cs_1"]);
    let wait = Wait {
        session_ids: Some(vec!["cs_1".into()]),
        mode: WaitMode::All,
        timeout: Duration::from_secs(5),
    };
    let answer = s.workbench.wait_with_cloud("t_parent", wait).await.expect("waited");
    assert_eq!(answer.results.len(), 1);
    assert_eq!(answer.results[0].last_message, "The build is green.");

    // Another session's cloud child is still not this one's to archive.
    let refused = s
        .workbench
        .archive_cloud_child("t_parent", "cs_other")
        .await
        .expect_err("not yours");
    assert_eq!(refused.code, OrchCode::NotYourSession);
}

/// With Gateway's action relay on, the archive goes to Gateway as `session.archive`, and the agent hears that it waits
/// on the person; with it off, the old refusal stands and no action is asked.
#[tokio::test]
async fn archive_session_on_a_cloud_child_goes_through_the_relay_only_when_it_is_on() {
    use crate::action_relay::fake_gateway::FakeGateway as Relay;
    for on in [true, false] {
        let waits = json!({"id": "act_1", "status": "awaiting_approval"});
        let relay = Relay::start(
            json!({"actionRelay": on}),
            vec![(("POST", "/v1/actions"), (200, waits))],
        )
        .await;
        let s = setup_with(
            &format!("relay-{on}"),
            true,
            &["ns_1"],
            "acceptEdits",
            Some(relay.client("k")),
        );
        running_child(&s).await;
        let answer = tool(&s, "archive_session", json!({"session_id": "cs_1"})).await;
        let asked = relay.to("/v1/actions");
        if on {
            assert_ne!(answer["isError"], true, "{answer}");
            let text = tool_text(&answer);
            assert_eq!(text["status"], "awaiting_approval", "{text}");
            assert_eq!(text["request_id"], "act_1");
            assert!(
                text["next"]
                    .as_str()
                    .is_some_and(|next| next.contains("app.action_status"))
            );
            assert_eq!(asked.len(), 1);
            assert_eq!(
                asked[0].body,
                json!({"action": "session.archive", "target": ["cs_1"], "args": {}})
            );
        } else {
            assert_eq!(tool_text(&answer), json!({"code": "failed", "message": NO_ARCHIVE}));
            assert!(asked.is_empty(), "{asked:?}");
        }
    }
}

/// At the limit of kept machines only the person can make a place. The agent reads what to tell them, not what the
/// person reads for a start of their own ("Archive a cloud session first"), which it is not allowed to do.
#[tokio::test]
async fn a_start_at_the_machine_limit_says_what_to_tell_the_person() {
    let s = setup("machine-limit", true, &["ns_1"], "acceptEdits");
    *s.gateway.refuse.lock().expect("refuse") = Some(CloudRefusal {
        status: 429,
        code: Some(MACHINE_LIMIT.into()),
        message: words::start_refusal(429, Some(MACHINE_LIMIT)).into(),
    });
    let refused = gateway_start(&s, child("Build it.", None))
        .await
        .expect_err("no place left");
    assert_eq!(refused.gateway_code.as_deref(), Some(MACHINE_LIMIT));
    assert_eq!(refused.message, MACHINE_LIMIT_WORDS);
    assert!(refused.message.contains("Do not try again"));
    assert!(s.gateway.starts.lock().expect("starts").is_empty());
}

#[tokio::test]
async fn deleting_a_cloud_child_with_no_machine_removes_its_row() {
    let s = setup("forget", true, &["ns_1"], "acceptEdits");
    let started = gateway_start(&s, child("Render the pack.", None))
        .await
        .expect("started");
    let root = s.dir.join("attachments");

    // Its machine is gone, so the app's Delete reaches the store with the child's own id (`wb_thread_delete`).
    let left = s
        .workbench
        .delete_thread_and_attachments(&started.id, false, Ok(root.clone()))
        .await
        .expect("deleted");
    assert_eq!(left, None);
    assert!(s.workbench.store().reader().cloud_children().expect("read").is_empty());
    // Its parent and Gateway's session are not touched.
    assert!(s.workbench.record("t_parent").is_ok());
    assert!(s.gateway.stops.lock().expect("stops").is_empty());

    // A second delete finds nothing, as for any session.
    let again = s
        .workbench
        .delete_thread_and_attachments(&started.id, false, Ok(root))
        .await
        .expect_err("gone");
    assert_eq!(again, format!("No session {}.", started.id));
}

fn placed(location: placement::Location, device: Option<&str>) -> placement::Placement {
    placement::Placement {
        location,
        device: device.map(str::to_string),
    }
}

#[tokio::test]
async fn auto_follows_the_projects_runs_on_and_cloud_starts_a_gateway_child() {
    use crate::project_defaults::{ProjectDefaults, RunsOn};
    use placement::Location;
    let s = setup("placement", true, &["ns_1"], "acceptEdits");
    let project = s.workbench.record("t_parent").expect("parent").summary.project_id;
    let place = |location, device| s.workbench.place_child("t_parent", &placed(location, device));

    assert_eq!(place(Location::Auto, None).expect("auto"), ChildTransport::Local);
    assert_eq!(place(Location::Cloud, None).expect("cloud"), ChildTransport::Gateway);
    s.workbench
        .set_project_defaults(
            &project,
            ProjectDefaults {
                runs_on: Some(RunsOn::Cloud),
                ..Default::default()
            },
        )
        .expect("defaults");
    let auto = place(Location::Auto, None).expect("auto");
    assert_eq!(auto, ChildTransport::Gateway);
    assert_eq!(place(Location::Local, None).expect("local"), ChildTransport::Local);

    // `auto` on a Runs on Cloud project starts a Gateway child.
    let started = s
        .workbench
        .start_child_on("t_parent", child("Build it.", None), auto)
        .await
        .expect("started");
    assert!(matches!(started, ChildStart::Gateway(_)), "{started:?}");
    assert_eq!(s.gateway.starts.lock().expect("starts").len(), 1);

    // A device: only this computer, and never with a cloud location.
    let (_, name) = s.workbench.store().computer_identity().expect("identity");
    let upper = name.to_uppercase();
    assert_eq!(
        place(Location::Local, Some(&upper)).expect("this computer"),
        ChildTransport::Local
    );
    let other = place(Location::Local, Some("someone-elses-laptop")).expect_err("other device");
    assert_eq!(other.gateway_code.as_deref(), Some("device_unavailable"));
    assert_eq!(
        place(Location::Cloud, Some(&name)).expect_err("device in cloud").code,
        OrchCode::BadInput
    );
}

#[test]
fn start_session_takes_location_and_device_and_says_when_to_pick_each() {
    let tools = crate::orchestra::tools::list(crate::linked::SubsessionAgents::all());
    let start = tools
        .iter()
        .find(|tool| tool["name"] == "start_session")
        .expect("start_session");
    let props = &start["inputSchema"]["properties"];
    assert_eq!(props["location"]["enum"], json!(["auto", "cloud", "local"]));
    assert_eq!(props["location"]["default"], "auto");
    let words = props["location"]["description"].as_str().expect("words");
    for phrase in [
        "auto: the project's Runs on default",
        "cloud: a cloud machine of its own",
        "while this computer sleeps",
        "local: a worktree on this computer",
        "uncommitted files",
    ] {
        assert!(words.contains(phrase), "{phrase}: {words}");
    }
    assert!(
        props["device"]["description"]
            .as_str()
            .expect("device")
            .contains("by its name or id")
    );
    assert_eq!(start["inputSchema"]["required"], json!(["agent", "prompt"]));
}
