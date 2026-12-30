//! The app actions over Gateway's relay: which runs get them, and what each tool sends and answers.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::super::AppActions;
use crate::action_relay::fake_gateway::FakeGateway;
use crate::driver::{Out, Protocol, Say};
use crate::event::{ThreadSummary, Usage};
use crate::mcp_servers::SessionMcp;
use crate::process::Spawn;
use crate::store::{Store, ThreadRecord};
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Result, Workbench};

const SCOPE: &str = "gateway|personal";
const CALLER: &str = "cloud-run";

/// A local engine decides as before; elsewhere a top-level run gets the relay only while Gateway serves it.
#[test]
fn the_relay_replaces_the_local_catalog_only_elsewhere_and_only_when_on() {
    for (elsewhere, relay, expected) in [
        (false, false, AppActions::Full),
        (false, true, AppActions::Full),
        (true, false, AppActions::Full),
        (true, true, AppActions::Relay),
    ] {
        assert_eq!(
            AppActions::decide(true, true, false, elsewhere, relay),
            expected,
            "elsewhere {elsewhere}, relay {relay}"
        );
    }
    // A subsession and a run that is offered no app tools keep today's answer.
    assert_eq!(AppActions::decide(true, false, true, true, true), AppActions::Setup);
    assert_eq!(AppActions::decide(true, false, false, true, true), AppActions::None);
    assert_eq!(AppActions::decide(false, true, false, true, true), AppActions::None);
}

struct Machine {
    gateway: String,
}

impl Host for Machine {
    fn bots_gateway(&self) -> Option<nexus_client::Client> {
        let mut options = nexus_client::ClientOptions::new(&self.gateway);
        options.api_key = Some("nxm_machine".into());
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

/// A workbench with one top-level run in `mode`, armed as a launch arms it on a cloud machine or not. Answers the
/// workbench, its folder, and the run's grant.
async fn armed(gateway: &str, cloud: bool, mode: &str) -> (Workbench, tempfile::TempDir, super::super::Grant) {
    nexus_client::install_tls();
    let root = tempfile::tempdir().expect("project folder");
    let store = Store::in_memory().expect("store");
    let project = store.add_project(root.path(), 1).expect("project");
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": CALLER, "projectId": project.id, "title": "Cloud run", "agent": "claude",
        "permissionMode": mode, "via": "nexus", "status": "idle", "costUsd": 0,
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
    let grant = live.state().grant.clone().expect("a grant");
    (wb, root, grant)
}

async fn call(wb: &Workbench, grant: &super::super::Grant, name: &str, args: Value) -> (bool, Value) {
    let args = args.as_object().cloned().unwrap_or_default();
    let answer = super::super::actions::call(wb, CALLER, Some(grant), name, &args)
        .await
        .expect("one of the tools");
    let text = answer["content"][0]["text"].as_str().expect("text");
    (answer["isError"] == true, serde_json::from_str(text).expect("JSON"))
}

fn catalog() -> Value {
    json!({"actor": {"kind": "cloud_session", "id": "cs_1"}, "actions": [
        {"id": "session.archive", "class": "state", "tier": "reversible", "summary": "Archive sessions.",
         "args": {"type": "object"}, "granted": true},
        {"id": "session.open", "class": "window", "tier": "reversible", "summary": "Open a session.",
         "args": {"type": "object"}, "granted": false, "reason": "window_not_granted", "message": "Not granted."},
    ]})
}

#[tokio::test]
async fn a_cloud_run_finds_and_runs_actions_through_gateway_when_the_relay_is_on() {
    let queued = json!({"id": "act_9", "status": "queued"});
    let gateway = FakeGateway::start(
        json!({"actionRelay": true}),
        vec![
            (("GET", "/v1/actions/catalog"), (200, catalog())),
            (("POST", "/v1/actions"), (200, queued)),
            (
                ("GET", "/v1/actions/act_9"),
                (200, json!({"id": "act_9", "status": "done", "result": {"ok": 1}})),
            ),
        ],
    )
    .await;
    let (wb, _root, grant) = armed(&gateway.url, true, "default").await;
    assert_eq!(grant.toolsets.app, AppActions::Relay);

    let (failed, found) = call(&wb, &grant, "find_app_action", json!({"query": "open"})).await;
    assert!(!failed, "{found}");
    let ids: Vec<&str> = found["actions"]
        .as_array()
        .expect("actions")
        .iter()
        .filter_map(|a| a["id"].as_str())
        .collect();
    assert_eq!(ids, ["session.open"]);
    assert_eq!(found["actions"][0]["class"], "window");
    assert_eq!(found["actions"][0]["reason"], "window_not_granted");

    let args = json!({"id": "session.pin", "args": {"session_ids": ["local-1"], "pinned": true}});
    let (failed, done) = call(&wb, &grant, "do_app_action", args).await;
    assert!(!failed, "{done}");
    assert_eq!(done["status"], "queued");
    assert!(
        done["next"].as_str().is_some_and(|next| next.contains("computer")),
        "{done}"
    );
    let sent = gateway.to("/v1/actions");
    assert_eq!(
        sent[0].body,
        json!({"action": "session.pin", "target": ["local-1"], "args": {"pinned": true}})
    );
    assert!(sent[0].headers["authorization"].contains("nxm_machine"));

    let status = json!({"id": "app.action_status", "args": {"id": "act_9"}});
    let (_, read) = call(&wb, &grant, "do_app_action", status).await;
    assert_eq!((&read["status"], &read["result"]), (&json!("done"), &json!({"ok": 1})));
}

#[tokio::test]
async fn a_refusal_keeps_gateways_reason_and_plan_mode_still_changes_nothing() {
    let refused = json!({"id": "act_2", "status": "refused", "reason": "not_granted", "message": "Off for bots."});
    let gateway = FakeGateway::start(
        json!({"actionRelay": true}),
        vec![(("POST", "/v1/actions"), (200, refused))],
    )
    .await;
    let (wb, _root, grant) = armed(&gateway.url, true, "default").await;
    let args = json!({"id": "session.archive", "args": {"session_ids": ["cs_2"]}});
    let (failed, answer) = call(&wb, &grant, "do_app_action", args.clone()).await;
    assert!(failed);
    assert_eq!(answer["code"], "not_granted", "{answer}");
    assert_eq!(answer["message"], "Off for bots.");

    let (wb, _root, grant) = armed(&gateway.url, true, "plan").await;
    let before = gateway.to("/v1/actions").len();
    let (failed, answer) = call(&wb, &grant, "do_app_action", args).await;
    assert!(failed);
    assert_eq!(answer["code"], "plan_mode", "{answer}");
    assert_eq!(gateway.to("/v1/actions").len(), before, "nothing reached Gateway");
}

/// Off, or on the person's own computer, the run keeps the local catalog and Gateway hears no action request.
#[tokio::test]
async fn without_the_relay_or_on_a_local_engine_the_local_catalog_stays() {
    for (cloud, on) in [(true, false), (false, true), (false, false)] {
        let gateway = FakeGateway::start(json!({"actionRelay": on}), vec![]).await;
        let (wb, _root, grant) = armed(&gateway.url, cloud, "default").await;
        assert_eq!(grant.toolsets.app, AppActions::Full, "cloud {cloud}, on {on}");
        let (failed, found) = call(&wb, &grant, "find_app_action", json!({"query": "archive"})).await;
        assert!(!failed);
        assert_eq!(found["actions"][0]["id"], "session.archive", "the engine's own catalog");
        assert!(gateway.to("/v1/actions/catalog").is_empty());
    }
}
