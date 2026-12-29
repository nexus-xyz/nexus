//! An `action` item from the computer inbox: which ones run, against whose sessions, and the ack each one gets.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::*;
use crate::action_relay::fake_gateway::FakeGateway;
use crate::event::{ThreadSummary, Usage};
use crate::store::{Store, ThreadRecord};
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

const SCOPE: &str = "gw|org";

/// Keeps the person's notices. No window is open.
#[derive(Default)]
struct Quiet {
    notices: std::sync::Mutex<Vec<String>>,
}

impl Host for Quiet {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
        Box::pin(async { Err("no launches here".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, emit: Emit) {
        if let Emit::AppAction(notice) = emit {
            self.notices.lock().expect("notices").push(notice.text);
        }
    }
}

fn record(id: &str, project_id: &str, scope: &str) -> ThreadRecord {
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": id, "projectId": project_id, "title": id, "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    }))
    .expect("a summary");
    ThreadRecord {
        summary,
        native_id: "n".into(),
        native_started: false,
        scope: scope.into(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    }
}

/// The person's session `mine`, a session `foreign` of another organization, and one project.
fn bench() -> (Workbench, Arc<Quiet>, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let config = Config {
        scope: SCOPE.into(),
        shell: crate::process::Shell::sh(),
        ..Config::default()
    };
    let host = Arc::new(Quiet::default());
    let workbench = Workbench::new(Store::in_memory().expect("a store"), host.clone(), config).expect("a workbench");
    let project = workbench.add_project(dir.path()).expect("a project");
    for record in [
        record("mine", &project.id, SCOPE),
        record("foreign", &project.id, "gw|another-org"),
    ] {
        workbench.store().insert_thread(&record).expect("saved");
    }
    (workbench, host, dir)
}

fn item(action: &str, targets: Value, args: Value) -> Value {
    json!({"requestId": "act_1", "action": action, "targets": targets, "args": args,
           "actor": {"kind": "bot_run", "id": "bot_1", "name": "Triage bot"}})
}

#[test]
fn a_state_action_runs_on_the_persons_own_session_and_the_person_sees_who_did_it() {
    let (workbench, host, _dir) = bench();
    let ack = handle_action_item(
        &workbench,
        &item("session.pin", json!(["mine"]), json!({"pinned": true})),
    );
    assert_eq!(ack["status"], "done", "{ack}");
    assert_eq!(ack["result"]["changed"], json!(["mine"]));
    assert!(
        ack["result"]["undo"]
            .as_str()
            .is_some_and(|token| token.starts_with("u_")),
        "{ack}"
    );
    assert!(workbench.record("mine").expect("a session").summary.pinned);
    let notices = host.notices.lock().expect("notices").clone();
    assert_eq!(notices, ["“Triage bot” pinned 1 session."]);
}

#[test]
fn a_session_that_is_not_the_persons_or_not_here_is_refused_and_nothing_changes() {
    let (workbench, _host, _dir) = bench();
    for (targets, reason) in [
        (json!(["mine", "foreign"]), "not_own"),
        (json!(["mine", "gone"]), "not_found"),
    ] {
        let ack = handle_action_item(&workbench, &item("session.archive", targets, json!({})));
        assert_eq!(ack["status"], "refused");
        assert_eq!(ack["reason"], reason, "{ack}");
    }
    assert!(!workbench.record("mine").expect("a session").summary.archived);
}

#[test]
fn an_action_the_relay_does_not_carry_is_unknown() {
    let (workbench, _host, _dir) = bench();
    for id in ["session.delete", "setting.set", "no.such"] {
        let ack = handle_action_item(&workbench, &item(id, json!(["mine"]), json!({})));
        assert_eq!(ack["reason"], "unknown_action", "{id}: {ack}");
    }
}

#[test]
fn a_window_action_with_no_window_open_is_ui_unavailable_with_the_hint() {
    let (workbench, _host, _dir) = bench();
    let ack = handle_action_item(&workbench, &item("session.open", json!(["mine"]), json!({})));
    assert_eq!(ack["status"], "refused");
    assert_eq!(ack["reason"], "ui_unavailable");
    assert!(
        ack["message"]
            .as_str()
            .is_some_and(|text| text.contains("notification")),
        "{ack}"
    );
}

#[test]
fn the_targets_go_back_under_the_key_each_action_names() {
    let args = |id: &str, targets: &[&str]| {
        let targets = targets.iter().map(|id| id.to_string()).collect();
        engine_args(
            id,
            targets,
            json!({"session_ids": ["smuggled"], "pinned": false})
                .as_object()
                .cloned()
                .expect("an object"),
        )
    };
    assert_eq!(
        Value::Object(args("session.pin", &["a", "b"]).expect("args")),
        json!({"session_ids": ["a", "b"], "pinned": false})
    );
    assert_eq!(args("session.rename", &["a"]).expect("args")["session_id"], "a");
    assert!(args("session.rename", &["a", "b"]).is_err());
    assert_eq!(args("project.pin", &["p"]).expect("args")["project_ids"], json!(["p"]));
    assert!(args("settings.open", &["a"]).is_err());
    assert!(!args("settings.open", &[]).expect("args").contains_key("session_ids"));
}

#[tokio::test]
async fn a_read_runs_each_action_item_acks_it_and_leaves_other_kinds() {
    let (workbench, _host, _dir) = bench();
    let inbox = json!({"items": [
        {"id": "it_1", "kind": "action", "payload": item("session.pin", json!(["mine"]), json!({}))},
        {"id": "it_2", "kind": "session", "payload": {}},
    ]});
    let gateway = FakeGateway::start(
        json!({"actionRelay": true}),
        vec![
            (("GET", "/v1/computers/c1/inbox?wait=25"), (200, inbox)),
            (("POST", "/v1/computers/c1/inbox/it_1/ack"), (200, json!({}))),
        ],
    )
    .await;
    let wait = workbench.action_inbox_once(&gateway.client("k"), "c1").await;
    assert_eq!(wait, PACE);
    let acks = gateway.to("/v1/computers/c1/inbox/it_1/ack");
    assert_eq!(acks.len(), 1);
    assert_eq!(acks[0].body["result"]["status"], "done", "{:?}", acks[0]);
    assert!(
        gateway.to("/v1/computers/c1/inbox/it_2/ack").is_empty(),
        "another kind is not this reader's"
    );
    assert!(workbench.record("mine").expect("a session").summary.pinned);
}

#[tokio::test]
async fn a_gateway_without_the_inbox_is_read_again_only_after_a_while() {
    let (workbench, _host, _dir) = bench();
    let gateway = FakeGateway::start(json!({"actionRelay": true}), vec![]).await;
    assert_eq!(workbench.action_inbox_once(&gateway.client("k"), "c1").await, IDLE);
}
