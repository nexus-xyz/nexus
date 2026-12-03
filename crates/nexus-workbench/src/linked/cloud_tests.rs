use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use serde_json::json;

use super::*;
use crate::event::{ThreadSummary, Usage};
use crate::store::Store;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

/// A Gateway that keeps each start and answers with `answer`.
#[derive(Default)]
struct FakeGateway {
    starts: Mutex<Vec<CloudStart>>,
    refuse: Mutex<Option<CloudRefusal>>,
}

impl CloudSessions for Arc<FakeGateway> {
    fn start(&self, start: CloudStart) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        let this = self.clone();
        Box::pin(async move {
            if let Some(refusal) = this.refuse.lock().expect("refuse").clone() {
                return Err(refusal);
            }
            let id = format!("cs_{}", start.idempotency_key.len());
            this.starts.lock().expect("starts").push(start);
            Ok(CloudSession {
                id,
                state: CloudState::Starting,
                title: None,
                error: None,
                thread_id: None,
            })
        })
    }

    fn read(&self, id: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        Box::pin(async move {
            Ok(CloudSession {
                id,
                state: CloudState::Running,
                title: None,
                error: None,
                thread_id: None,
            })
        })
    }
}

struct TestHost {
    gateway: Option<Arc<FakeGateway>>,
}

impl Host for TestHost {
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
    };
    let config = Config {
        scope: "gw|org".into(),
        ..Config::default()
    };
    let workbench = Workbench::new(Store::in_memory().expect("store"), Arc::new(host), config).expect("workbench");
    let project = workbench.add_project(&dir).expect("project");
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
               "startedBy": {"kind": "session", "id": "ns_now"}})
    );
    assert!(started.id.starts_with("cs_"));
    assert_eq!((started.depth, started.agent), (1, SessionAgent::Codex));
    assert_eq!(
        s.workbench.cloud_children("t_parent").expect("children"),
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
async fn gateway_sessions_post_the_start_and_read_a_refusal() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let (url, server) = crate::agent_launch::tests::fake_gateway(move |path, body| {
        log.lock().expect("log").push((path.to_string(), body.to_string()));
        match path {
            "/v1/sessions" if body.contains("\"full\"") => (
                409,
                json!({"error": {"code": "depth_limit", "message": "Too deep", "nexus": {"limit": 4}}}),
            ),
            "/v1/sessions" => (
                201,
                json!({"id": "cs_abc", "state": "starting", "title": "T", "error": null, "threadId": null,
                       "repo": "acme/site", "agent": "codex"}),
            ),
            "/v1/sessions/cs_abc" => (200, json!({"id": "cs_abc", "state": "running", "threadId": "t_1"})),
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
    };
    let session = sessions.start(start.clone()).await.expect("started");
    assert_eq!((session.id.as_str(), session.state), ("cs_abc", CloudState::Starting));
    let (path, body) = seen.lock().expect("log")[0].clone();
    assert_eq!(path, "/v1/sessions");
    assert_eq!(
        serde_json::from_str::<Value>(&body).expect("json"),
        serde_json::to_value(&start).expect("start")
    );
    let read = sessions.read("cs_abc".into()).await.expect("read");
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
    assert_eq!(refusal_error(refused).gateway_code.as_deref(), Some("depth_limit"));
    server.abort();
}
