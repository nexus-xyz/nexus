//! Exercise the real awaited launch boundary without starting an agent or PTY.
use crate::event::{ThreadSummary, Usage};
use crate::store::{Store, ThreadRecord};
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench};
use futures::future::BoxFuture;
use serde_json::json;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

struct HeldHost(Mutex<Option<tokio::sync::oneshot::Receiver<bool>>>);
impl Host for HeldHost {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
        Box::pin(async { panic!("guard fixture never launches an agent") })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
    fn marks_commits(&self) -> BoxFuture<'static, bool> {
        let reply = self
            .0
            .lock()
            .expect("held lookup lock")
            .take()
            .expect("one held lookup");
        Box::pin(async move { reply.await.unwrap_or(false) })
    }
}

#[tokio::test]
async fn revoked_during_commit_lookup_cannot_launch_and_a_fresh_owner_can_stage() {
    let store = Store::in_memory().expect("fixture store");
    let project = store.add_project(&std::env::temp_dir(), 100).expect("fixture project");
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id":"commands-guard", "projectId":project.id, "title":"Guard fixture", "agent":"claude",
        "model":null, "permissionMode":"default", "via":"nexus", "status":"idle", "costUsd":0.,
        "nexusSessions":[], "createdAt":100, "updatedAt":100, "archived":false
    }))
    .expect("fixture thread summary");
    store
        .insert_thread(&ThreadRecord {
            summary,
            native_id: "native".into(),
            native_started: false,
            scope: "scope".into(),
            fork_from: None,
            seed: None,
            automatic_title: false,
            delivered_seq: 0,
            halt: None,
        })
        .expect("fixture thread");
    let (release, wait) = tokio::sync::oneshot::channel();
    let wb = Workbench::new(
        store,
        Arc::new(HeldHost(Mutex::new(Some(wait)))),
        Config {
            terminal: true,
            scope: "scope".into(),
            ..Config::default()
        },
    )
    .expect("fixture workbench");
    let staged = wb
        .terminal(
            "commands-guard",
            "request_user",
            json!({"command":"echo guarded", "request_id":"one"}),
            true,
        )
        .await
        .expect("stage original command");
    let live = AtomicBool::new(true);
    let valid = || live.load(Ordering::SeqCst);
    let mut execute = std::pin::pin!(wb.terminal_guarded(
        "commands-guard",
        "execute",
        json!({"id":staged["id"], "command":staged["command"]}),
        true,
        &valid
    ));
    assert!(futures::poll!(execute.as_mut()).is_pending());
    live.store(false, Ordering::SeqCst);
    release.send(false).expect("release held commit lookup");
    assert_eq!(
        execute.await.expect_err("revoked owner cannot launch"),
        "terminal_not_found"
    );
    let entry = wb
        .inner
        .terminals
        .find(
            "scope",
            "commands-guard",
            staged["id"].as_str().expect("staged command id"),
        )
        .expect("original entry survives refused launch");
    assert_eq!(entry.info().status, "awaitingUser");
    assert!(entry.info().started_at.is_none());
    let fresh = wb
        .terminal_guarded(
            "commands-guard",
            "request_user",
            json!({"command":"echo fresh", "request_id":"two"}),
            true,
            &|| true,
        )
        .await
        .expect("fresh owner can stage");
    assert_eq!(fresh["status"], "awaitingUser");
    assert_ne!(fresh["id"], staged["id"]);
}

#[cfg(feature = "copilot")]
#[tokio::test]
async fn copilot_in_plan_cannot_run_or_stage_a_terminal_command() {
    let store = super::tests::terminal_test_store("scope", "plan", &["copilot-plan"]);
    let mut record = store
        .thread("copilot-plan")
        .expect("read session")
        .expect("fixture session");
    record.summary.agent = crate::event::SessionAgent::Copilot;
    record.summary.via = crate::event::Via::Subscription;
    store.save_thread(&record).expect("save Copilot session");
    let workbench = Workbench::new(
        store,
        Arc::new(HeldHost(Mutex::new(None))),
        Config {
            terminal: true,
            scope: "scope".into(),
            ..Config::default()
        },
    )
    .expect("fixture workbench");

    for op in ["run", "request_user", "open"] {
        let refusal = workbench
            .terminal(
                "copilot-plan",
                op,
                json!({"command":"echo fixture","request_id":op}),
                false,
            )
            .await
            .expect_err("Plan must refuse the command");
        assert!(refusal.starts_with("terminal_plan_mode:"), "{op}: {refusal}");
    }
}

#[cfg(feature = "copilot")]
#[tokio::test]
async fn terminal_mcp_reads_stay_in_the_callers_session_and_hide_private_output() {
    let store = super::tests::terminal_test_store("scope", "default", &["caller", "sibling"]);
    let folder = tempfile::tempdir().expect("fixture project");
    let mut caller = store.thread("caller").expect("load caller").expect("caller");
    caller.summary.agent = crate::event::SessionAgent::Copilot;
    store.save_thread(&caller).expect("save caller");
    let mut other = store
        .thread("sibling")
        .expect("load sibling session")
        .expect("sibling session");
    other.summary.id = "other-project".into();
    other.summary.project_id = store.add_project(folder.path(), 100).expect("second project").id;
    store.insert_thread(&other).expect("insert other project session");
    let wb = Workbench::new(
        store,
        Arc::new(HeldHost(Mutex::new(None))),
        Config {
            terminal: true,
            scope: "scope".into(),
            ..Config::default()
        },
    )
    .expect("fixture workbench");

    let stage = |thread: &str, private: bool| {
        let command = "fixture command";
        let entry = wb
            .inner
            .terminals
            .stage(
                "scope",
                thread,
                folder.path().into(),
                &json!({"command":command,"request_id":if private {"private"} else {"public"}}),
            )
            .expect("stage fixture");
        let mut state = entry.state();
        state.info.private = private;
        state.output.push(if private {
            b"private fixture output"
        } else {
            b"visible fixture output"
        });
        state.info.id.clone()
    };
    let public = stage("caller", false);
    let private = stage("caller", true);
    let sibling = stage("sibling", false);
    let other = stage("other-project", false);
    let call = async |name, args| {
        let reply = super::super::tools::call(&wb, "caller", name, args)
            .await
            .expect("terminal MCP result");
        serde_json::from_str::<serde_json::Value>(reply["content"][0]["text"].as_str().expect("MCP text"))
            .expect("parse MCP payload")
    };

    let list = call("terminal_list", json!({"threadId":"sibling"})).await;
    let ids: Vec<_> = list
        .as_array()
        .expect("terminal history")
        .iter()
        .map(|entry| &entry["id"])
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&&json!(public)) && ids.contains(&&json!(private)));
    let private_entry = list
        .as_array()
        .expect("terminal history")
        .iter()
        .find(|entry| entry["id"] == private)
        .expect("private history entry");
    assert_eq!(private_entry["command"], "[Private command]");
    assert!(!list.to_string().contains("private fixture output"));
    assert_eq!(
        call("terminal_read", json!({"id":public})).await["output"],
        "visible fixture output"
    );
    assert_eq!(
        call("terminal_read", json!({"id":private})).await["code"],
        "terminal_private"
    );
    for id in [sibling, other] {
        assert_eq!(
            call("terminal_read", json!({"id":id})).await["code"],
            "terminal_not_found"
        );
    }
}
