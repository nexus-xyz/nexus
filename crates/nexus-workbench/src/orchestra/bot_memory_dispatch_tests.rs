//! The bot memory tools through the app server: a run armed on a cloud machine that Gateway serves lists them and
//! sends each call to Gateway with the machine's credential; any other run lists none and sends no memory request.

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::driver::{Out, Protocol, Say};
use crate::event::{ThreadSummary, Usage};
use crate::mcp_servers::SessionMcp;
use crate::process::Spawn;
use crate::store::{Store, ThreadRecord};
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Result, Workbench};

const SCOPE: &str = "gateway|personal";
const CALLER: &str = "bot-run";
const MACHINE_KEY: &str = "nxm_machine_key_fixture";

/// One request the fake Gateway saw: its method, path, `Authorization`, and its local run's id and token headers
/// joined by a space.
type Seen = Arc<Mutex<Vec<(String, String, String, String)>>>;

/// A Gateway that answers the account with `features`, a search with one hit, and anything else with 404.
async fn gateway(features: Value) -> (String, Seen, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let task = nexus_task::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let head = loop {
                let Ok(n) = stream.read(&mut chunk).await else {
                    break String::new();
                };
                if n == 0 {
                    break String::new();
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break String::from_utf8_lossy(&buf[..end]).to_string();
                }
            };
            let mut lines = head.lines();
            let mut start = lines.next().unwrap_or_default().split(' ');
            let (method, path) = (start.next().unwrap_or_default(), start.next().unwrap_or_default());
            let headers: Vec<(String, String)> = lines
                .filter_map(|line| line.split_once(':'))
                .map(|(key, value)| (key.trim().to_ascii_lowercase(), value.trim().to_string()))
                .collect();
            let header = |name: &str| {
                headers
                    .iter()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default()
            };
            let run = format!(
                "{} {}",
                header(nexus_client::bot_setup::RUN_HEADER),
                header(nexus_client::bot_setup::RUN_TOKEN_HEADER)
            );
            log.lock()
                .expect("log")
                .push((method.to_string(), path.to_string(), header("authorization"), run));
            let (status, body) = match (method, path) {
                ("GET", "/v1/tenants/me") => (200, json!({"tenant": {"id": "ten_1"}, "features": features})),
                ("POST", "/v1/bots/bot_ci/setup/proposals") => (
                    201,
                    json!({"id": "prp_1", "botId": "bot_ci", "state": "applied", "undoUntil": 1_798_621_200_000_i64}),
                ),
                ("POST", "/v1/bots/bot_ci/setup/preview") => (
                    200,
                    json!({"at": 1_798_563_600_000_i64,
                           "triggers": [{"index": 0, "kind": "time", "nextRuns": [1_798_621_200_000_i64]}]}),
                ),
                ("POST", "/v1/bots/proposals") => (
                    201,
                    json!({"id": "bpr_1", "state": "open", "name": "Support digest", "job": "Sum up.",
                           "projects": [], "triggers": [], "runtime": {}, "fromBotId": "bot_ci", "runId": "brun_1",
                           "createdAt": 1_798_563_600_000_i64, "settledAt": null, "botId": null}),
                ),
                ("POST", "/v1/bots/bot_ci/memory/search") => (
                    200,
                    json!({"results": [{"id": "line:3", "kind": "line", "snippet": "deploy on Tuesdays",
                                        "score": 1.0, "match": "text", "source": "run:run_1",
                                        "createdAt": "2026-12-01T00:00:00Z"}]}),
                ),
                _ => (
                    404,
                    json!({"error": {"code": "not_found", "message": "no such endpoint"}}),
                ),
            };
            let text = body.to_string();
            let reply = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                text.len()
            );
            let _ = stream.write_all(reply.as_bytes()).await;
        }
    });
    (url, seen, task)
}

/// A host signed in to the fake Gateway with the machine's key.
struct Machine {
    gateway: String,
}

impl Host for Machine {
    fn bots_gateway(&self) -> Option<nexus_client::Client> {
        let mut options = nexus_client::ClientOptions::new(&self.gateway);
        options.api_key = Some(MACHINE_KEY.into());
        Some(nexus_client::Client::new(options))
    }
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { Err("no launches here".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
}

struct Silent;
impl Protocol for Silent {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }
    fn say_with_seq(&mut self, _: Say, _: Option<i64>) -> Vec<Out> {
        vec![]
    }
    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

/// A workbench with one run, armed as a launch arms it, and the run's app server address and token.
async fn armed(gateway: &str, cloud: bool) -> (Workbench, tempfile::TempDir, String, String) {
    nexus_client::install_tls();
    let root = tempfile::tempdir().expect("project folder");
    let store = Store::in_memory().expect("store");
    let project = store.add_project(root.path(), 1).expect("project");
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": CALLER, "projectId": project.id, "title": "Bot run", "agent": "claude",
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0,
        "nexusSessions": [], "createdAt": 1, "updatedAt": 1, "archived": false, "orchestration": true
    }))
    .expect("session");
    store
        .insert_thread(&ThreadRecord {
            summary,
            native_id: "native".into(),
            native_started: false,
            scope: SCOPE.into(),
            fork_from: None,
            seed: None,
            automatic_title: false,
            delivered_seq: 0,
            halt: None,
        })
        .expect("insert session");
    let host = Arc::new(Machine {
        gateway: gateway.to_string(),
    });
    let config = Config {
        scope: SCOPE.into(),
        ..Config::default()
    };
    let wb = Workbench::new(store, host, config).expect("workbench");
    if cloud {
        let awake = crate::machine_awake::MachineAwake::load(&root.path().join("keep-awake.json"));
        wb.set_machine_awake(Arc::new(awake));
    }
    let record = wb.record(CALLER).expect("run");
    let (live, _input) = crate::test_live::test_live(Silent);
    wb.inner
        .live
        .lock()
        .expect("live registry")
        .insert(CALLER.into(), live.clone());
    let mut spawn = Spawn {
        program: "fixture-unused".into(),
        cwd: root.path().into(),
        args: vec![],
        env: Default::default(),
    };
    wb.arm(&record, &live, &mut spawn, &mut SessionMcp::default(), None)
        .await;
    let grant = live.state().grant.clone().expect("a grant: the crew tools are on");
    let port = wb.orchestra().await.expect("loopback listener");
    (
        wb,
        root,
        format!("http://127.0.0.1:{port}/mcp/{}", grant.agent_id),
        grant.token,
    )
}

async fn rpc(url: &str, token: &str, method: &str, params: Value) -> Value {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let text = reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("client")
        .post(url)
        .bearer_auth(token)
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .expect("loopback request")
        .text()
        .await
        .expect("body");
    serde_json::from_str(&text).unwrap_or_else(|_| {
        text.lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|frame| frame.get("result").is_some() || frame.get("error").is_some())
            .unwrap_or_else(|| panic!("RPC response: {text}"))
    })
}

#[tokio::test]
async fn a_tool_call_reaches_gateway_with_the_machine_key_only_on_a_served_cloud_machine() {
    for (cloud, features, served) in [
        (true, json!({"bots": true, "botMemory": true}), true),
        (true, json!({"bots": true}), false),
        (false, json!({"bots": true, "botMemory": true}), false),
    ] {
        let (url, seen, server) = gateway(features.clone()).await;
        let (_wb, _root, mcp, token) = armed(&url, cloud).await;
        let listed = rpc(&mcp, &token, "tools/list", json!({})).await;
        let names: Vec<&str> = listed["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        for name in super::bot_memory::NAMES {
            assert_eq!(names.contains(&name), served, "cloud {cloud}, {features}: {name}");
        }
        let called = rpc(
            &mcp,
            &token,
            "tools/call",
            json!({"name": "memory_search", "arguments": {"bot_id": "bot_ci", "query": "deploy"}}),
        )
        .await;
        let memory: Vec<_> = seen
            .lock()
            .expect("log")
            .iter()
            .filter(|(_, path, _, _)| path.contains("/memory"))
            .cloned()
            .collect();
        if served {
            let text = called["result"]["content"][0]["text"].as_str().expect("a tool answer");
            let answer: Value = serde_json::from_str(text).expect("JSON");
            assert_eq!(answer["results"][0]["id"], "line:3", "{called}");
            assert_eq!(memory.len(), 1, "{memory:?}");
            assert_eq!(memory[0].0, "POST");
            assert_eq!(memory[0].1, "/v1/bots/bot_ci/memory/search");
            assert!(
                memory[0].2.contains(MACHINE_KEY),
                "the machine's credential: {memory:?}"
            );
        } else {
            assert!(
                memory.is_empty(),
                "cloud {cloud}, {features}: no memory request: {memory:?}"
            );
            assert!(
                called.get("result").is_none_or(|result| result["isError"] == true),
                "{called}"
            );
        }
        server.abort();
    }
}

/// The setup tools travel under their own switch, on a cloud machine and a local one alike: a machine with bot memory
/// alone lists none of them.
#[tokio::test]
async fn a_bot_reaches_its_setup_on_any_machine_where_gateway_serves_it() {
    for (cloud, features, served) in [
        (true, json!({"bots": true, "botMemory": true, "botSetup": true}), true),
        (false, json!({"bots": true, "botSetup": true}), true),
        (true, json!({"bots": true, "botMemory": true}), false),
        (false, json!({"bots": true, "botMemory": true}), false),
    ] {
        let (url, seen, server) = gateway(features.clone()).await;
        let (_wb, _root, mcp, token) = armed(&url, cloud).await;
        let listed = rpc(&mcp, &token, "tools/list", json!({})).await;
        let listed = listed["result"]["tools"].as_array().expect("tools");
        for name in super::bot_setup::NAMES {
            assert_eq!(
                listed.iter().any(|tool| tool["name"] == name),
                served,
                "cloud {cloud}, {features}: {name}"
            );
        }
        let call = json!({"name": "read_bot_setup", "arguments": {"bot_id": "bot_ci"}});
        rpc(&mcp, &token, "tools/call", call).await;
        let asked = seen.lock().expect("log").iter().any(|(method, path, auth, run)| {
            method == "GET" && path == "/v1/bots/bot_ci/setup" && auth.contains(MACHINE_KEY) && run.trim().is_empty()
        });
        assert_eq!(asked, served, "cloud {cloud}, {features}");
        server.abort();
    }
}

/// A local run's session sends its run's id and lease token with each setup call, a new bot's proposal among them;
/// Gateway's applied answer comes back with the undo window, and a preview with its times as text.
#[tokio::test]
async fn a_local_run_s_setup_call_names_its_run() {
    let (url, seen, server) = gateway(json!({"bots": true, "botSetup": true})).await;
    let (wb, _root, mcp, token) = armed(&url, false).await;
    let run = crate::schedules::local_bots::HeldRun {
        run_id: "brun_1".into(),
        token: "lease_tok".into(),
        lease_until_ms: 1_000,
        claimed_at: 0,
        began: true,
        thread_id: Some(CALLER.into()),
        claim: json!({}),
        session_id: None,
    };
    wb.store().save_held_bot_run(SCOPE, &run).expect("held");
    let call = |name: &str, arguments: Value| {
        let (mcp, token) = (mcp.clone(), token.clone());
        let call = json!({"name": name, "arguments": arguments});
        async move {
            let called = rpc(&mcp, &token, "tools/call", call).await;
            let text = called["result"]["content"][0]["text"].as_str().expect("a tool answer");
            serde_json::from_str::<Value>(text).expect("JSON")
        }
    };
    let proposed = call(
        "propose_bot_setup",
        json!({"bot_id": "bot_ci", "instructions": "Sum up."}),
    )
    .await;
    let next = proposed["next"].as_str().expect("next");
    assert!(
        next.contains("It is done") && next.contains("24 hours, until Wed 2026-12-30 09:00 UTC"),
        "{proposed}"
    );
    let previewed = call(
        "preview_bot_setup",
        json!({"bot_id": "bot_ci", "instructions": "Sum up."}),
    )
    .await;
    assert_eq!(
        previewed["triggers"][0]["nextRuns"],
        json!(["Wed 2026-12-30 09:00 UTC"]),
        "{previewed}"
    );
    let new_bot = json!({"name": "Support digest", "job": "Sum up.", "runtime": {"runs_on": "local"}});
    let made = call("propose_bot", new_bot).await;
    assert_eq!(made["proposal"]["id"], "bpr_1", "{made}");
    assert!(made["next"].as_str().expect("next").contains("must say yes"), "{made}");
    let sent: Vec<_> = seen
        .lock()
        .expect("log")
        .iter()
        .filter(|(method, _, _, _)| method == "POST")
        .map(|(_, path, auth, run)| (path.clone(), auth.contains(MACHINE_KEY), run.clone()))
        .collect();
    let run = "brun_1 lease_tok".to_string();
    assert_eq!(
        sent,
        vec![
            ("/v1/bots/bot_ci/setup/proposals".to_string(), true, run.clone()),
            ("/v1/bots/bot_ci/setup/preview".to_string(), true, run.clone()),
            ("/v1/bots/proposals".to_string(), true, run),
        ]
    );
    server.abort();
}
