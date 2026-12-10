//! The app toolset end to end: the tools' answers, the policy gate and whose sessions an agent may touch.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Map, Value, json};

use super::*;
use crate::event::{ThreadSummary, Usage};
use crate::store::{Store, ThreadRecord};
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

const SCOPE: &str = "gw|org";

struct Quiet;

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
    fn emit(&self, _: Emit) {}
}

fn record(id: &str, project_id: &str, mode: &str, scope: &str) -> ThreadRecord {
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": id, "projectId": project_id, "title": id, "agent": "claude", "model": null,
        "permissionMode": mode, "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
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

struct Bench {
    workbench: Workbench,
    dirs: Vec<std::path::PathBuf>,
}

impl Drop for Bench {
    fn drop(&mut self) {
        for dir in &self.dirs {
            std::fs::remove_dir_all(dir).ok();
        }
    }
}

/// Two projects. The caller `lead` works in the first; `other` is in the second; `plan` is a caller in Plan mode;
/// `foreign` is in another organization; `side` is a side chat.
fn bench() -> Bench {
    let config = Config {
        scope: SCOPE.into(),
        shell: crate::process::Shell::sh(),
        ..Config::default()
    };
    let workbench = Workbench::new(Store::in_memory().expect("a store"), Arc::new(Quiet), config).expect("a workbench");
    let mut dirs = Vec::new();
    let mut projects = Vec::new();
    for _ in 0..2 {
        let dir = std::env::temp_dir().join(format!("nexus-app-tools-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).expect("a folder");
        projects.push(workbench.add_project(&dir).expect("a project"));
        dirs.push(dir);
    }
    let mut side = record("side", &projects[0].id, "default", SCOPE);
    side.summary.side_chat = true;
    for record in [
        record("lead", &projects[0].id, "default", SCOPE),
        record("plan", &projects[0].id, "plan", SCOPE),
        record("other", &projects[1].id, "default", SCOPE),
        record("foreign", &projects[1].id, "default", "gw|another-org"),
        side,
    ] {
        workbench.store().insert_thread(&record).expect("saved");
    }
    Bench { workbench, dirs }
}

impl Bench {
    async fn call(&self, caller: &str, name: &str, args: Value) -> (bool, Value) {
        let args: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
        let answer = call(&self.workbench, caller, name, &args)
            .await
            .expect("one of the tools");
        let text = answer["content"][0]["text"].as_str().expect("text");
        (answer["isError"] == true, serde_json::from_str(text).expect("JSON"))
    }

    fn archived(&self, id: &str) -> bool {
        self.workbench.record(id).expect("a session").summary.archived
    }
}

#[tokio::test]
async fn an_agent_archives_a_session_in_another_project() {
    let bench = bench();
    let (failed, answer) = bench
        .call(
            "lead",
            DO,
            json!({"id": "session.archive", "args": {"session_ids": ["other"]}}),
        )
        .await;
    assert!(!failed, "{answer}");
    assert_eq!(answer, json!({"status": "done", "result": {"archived": ["other"]}}));
    assert!(bench.archived("other"));
}

#[tokio::test]
async fn sessions_of_another_organization_and_side_chats_are_not_the_persons() {
    let bench = bench();
    for target in ["foreign", "side"] {
        let (failed, answer) = bench
            .call(
                "lead",
                DO,
                json!({"id": "session.archive", "args": {"session_ids": [target]}}),
            )
            .await;
        assert!(failed);
        assert_eq!(answer["code"], "not_owned", "{target}");
        assert!(!bench.archived(target));
    }
    let (_, listed) = bench.call("lead", DO, json!({"id": "session.list"})).await;
    let ids: Vec<&str> = listed["result"]["sessions"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|row| row["id"].as_str())
        .collect();
    assert!(ids.contains(&"other") && !ids.contains(&"foreign") && !ids.contains(&"side"));
    let (failed, answer) = bench
        .call(
            "lead",
            DO,
            json!({"id": "session.archive", "args": {"session_ids": ["nope"]}}),
        )
        .await;
    assert!(failed);
    assert_eq!(answer["code"], "bad_input");
}

#[tokio::test]
async fn plan_mode_runs_reads_and_refuses_changes() {
    let bench = bench();
    let (failed, _) = bench.call("plan", DO, json!({"id": "session.list"})).await;
    assert!(!failed);
    let (failed, answer) = bench
        .call(
            "plan",
            DO,
            json!({"id": "session.pin", "args": {"session_ids": ["other"]}}),
        )
        .await;
    assert!(failed);
    assert_eq!(answer["code"], "plan_mode");
    assert!(!bench.workbench.record("other").expect("a session").summary.pinned);
}

#[tokio::test]
async fn a_caller_outside_the_signed_in_organization_is_refused() {
    let bench = bench();
    let (failed, answer) = bench.call("foreign", DO, json!({"id": "session.list"})).await;
    assert!(failed);
    assert_eq!(answer["code"], "org_mismatch");
}

#[tokio::test]
async fn find_lists_matches_and_do_refuses_an_unknown_id() {
    let bench = bench();
    let (failed, found) = bench.call("lead", FIND, json!({"query": "archive"})).await;
    assert!(!failed);
    let first = &found["actions"][0];
    assert_eq!(first["id"], "session.archive");
    assert_eq!(first["tier"], "reversible");
    assert_eq!(first["args"]["type"], "object");
    let (failed, answer) = bench.call("lead", DO, json!({"id": "session.delete_everything"})).await;
    assert!(failed);
    assert_eq!(answer["code"], "unknown_action");
    let (failed, answer) = bench.call("lead", DO, json!({})).await;
    assert!(failed);
    assert_eq!(answer["code"], "bad_input");
    assert!(
        call(&bench.workbench, "lead", "start_session", &Map::new())
            .await
            .is_none()
    );
}

/// The toolset's context budget: at most 300 tokens a session (P0 measured about 4 bytes a token for both agents),
/// whatever the catalog holds. The instructions line also fits the ~250 characters Codex shows its model.
#[test]
fn the_toolset_costs_at_most_300_tokens_and_codex_sees_its_whole_line() {
    let schemas = serde_json::to_string(&definitions()).expect("JSON");
    let bytes = schemas.len() + INSTRUCTIONS.len();
    assert!(
        bytes <= 1_200,
        "the app toolset takes {bytes} bytes, about {} tokens",
        bytes / 4
    );
    assert!(
        INSTRUCTIONS.len() <= 250,
        "Codex shows about 250 characters: {}",
        INSTRUCTIONS.len()
    );
    assert!(INSTRUCTIONS.split_whitespace().count() <= 40);
    // The catalog grows; the tools do not.
    assert_eq!(definitions().len(), 2);
    assert!(
        !schemas.contains("session.archive"),
        "no action is named in the schemas"
    );
}

#[test]
fn the_definitions_name_the_toolset_s_tools_in_order() {
    let names: Vec<String> = definitions()
        .iter()
        .filter_map(|tool| tool["name"].as_str().map(str::to_string))
        .collect();
    assert_eq!(names, NAMES);
    assert_eq!(definitions()[0]["annotations"]["readOnlyHint"], true);
}
