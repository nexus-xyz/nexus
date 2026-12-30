//! Nexus's own permission ask, end to end in a workbench: the gate opens it in the session's open approvals, and the
//! answer that every app sends (`answer_approval`) lets the waiting call go on or refuses it.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::Server;
use crate::driver::{Out, Protocol, Say};
use crate::event::{Decision, PermissionMode, Usage, WbEvent};
use crate::linked::OrchCode;
use crate::store::{Store, ThreadRecord};
use crate::test_live::test_live;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Result, Workbench};

struct Quiet;

impl Host for Quiet {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { panic!("no agent starts here") })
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
    fn say_with_seq(&mut self, _: Say, _seq: Option<i64>) -> Vec<Out> {
        vec![]
    }
    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

pub(crate) const SESSION: &str = "t";

/// A workbench with one running session in `mode`.
pub(crate) fn workbench(mode: &str) -> (Workbench, Arc<crate::Live>) {
    workbench_on(Store::in_memory().expect("a store"), mode)
}

/// A workbench on `store` with one running session in `mode`, in a project.
pub(crate) fn workbench_on(store: Store, mode: &str) -> (Workbench, Arc<crate::Live>) {
    let project = store.add_project(&std::env::temp_dir(), 1).expect("a project");
    let summary = json!({
        "id": SESSION, "projectId": project.id, "title": "Run it", "agent": "claude", "model": null,
        "permissionMode": mode, "via": "nexus", "status": "idle", "costUsd": 0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    });
    let record = ThreadRecord {
        summary: serde_json::from_value(summary).expect("a summary"),
        native_id: "native-t".into(),
        native_started: true,
        scope: "scope".into(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    };
    store.insert_thread(&record).expect("a session");
    let config = Config {
        scope: "scope".into(),
        ..Config::default()
    };
    let wb = Workbench::new(store, Arc::new(Quiet), config).expect("a workbench");
    let (live, _input) = test_live(Silent);
    wb.inner
        .live
        .lock()
        .expect("the agents")
        .insert(SESSION.into(), live.clone());
    (wb, live)
}

/// The id of the one ask open in the session.
fn open_ask(live: &crate::Live) -> String {
    let state = live.state();
    assert_eq!(state.pending.len(), 1, "one open approval");
    let (id, asked) = state.pending.iter().next().expect("an ask");
    let id = id.clone();
    assert!(asked.nexus.is_some(), "an ask of Nexus's");
    assert_eq!(asked.tool, "mcp__nexus_app__create_bot");
    assert!(!asked.deny_only, "the person can allow it");
    id
}

pub(crate) fn approvals(wb: &Workbench) -> Vec<WbEvent> {
    wb.events(SESSION, 0)
        .expect("the log")
        .into_iter()
        .map(|stored| stored.event)
        .filter(|event| matches!(event, WbEvent::Approval { .. } | WbEvent::ApprovalResolved { .. }))
        .collect()
}

fn create_bot(wb: &Workbench) -> impl Future<Output = std::result::Result<(), crate::linked::OrchError>> + '_ {
    wb.gate_tool(SESSION, Server::App, "create_bot", &Value::Null)
}

#[tokio::test]
async fn an_ask_waits_for_the_person_and_allow_lets_the_call_go_on() {
    let (wb, live) = workbench("default");
    let mut call = std::pin::pin!(create_bot(&wb));
    assert!(
        futures::poll!(call.as_mut()).is_pending(),
        "the call waits for the person"
    );
    let request = open_ask(&live);
    let events = approvals(&wb);
    let Some(WbEvent::Approval {
        suggestions, feature, ..
    }) = events.first()
    else {
        panic!("an approval: {events:?}");
    };
    assert_eq!(*feature, None, "every app can allow a plain approval");
    assert_eq!(suggestions[0].raw, json!("acceptForSession"));
    wb.answer_approval(SESSION, &request, Decision::Allow, None, None, None)
        .expect("the answer");
    assert!(call.await.is_ok());
    assert!(live.state().pending.is_empty(), "the ask is closed");
    assert!(matches!(
        approvals(&wb).last(),
        Some(WbEvent::ApprovalResolved {
            decision: Decision::Allow,
            ..
        })
    ));
    // Allowed once: the next call asks again.
    let mut again = std::pin::pin!(create_bot(&wb));
    assert!(futures::poll!(again.as_mut()).is_pending());
}

#[tokio::test]
async fn allow_for_this_session_holds_for_the_tools_later_calls() {
    let (wb, live) = workbench("default");
    let mut call = std::pin::pin!(create_bot(&wb));
    assert!(futures::poll!(call.as_mut()).is_pending());
    let request = open_ask(&live);
    // The phone's "Allow for this session" sends the suggestion's rule as well (`session_sync/control/answer.rs`).
    let rule = Some(json!("acceptForSession"));
    wb.answer_approval(SESSION, &request, Decision::AllowSession, None, rule, None)
        .expect("the answer");
    assert!(call.await.is_ok());
    assert!(create_bot(&wb).await.is_ok(), "no second ask");
    assert!(live.state().pending.is_empty());
    let mut other = std::pin::pin!(wb.gate_tool(SESSION, Server::App, "set_bots_policy", &Value::Null));
    assert!(futures::poll!(other.as_mut()).is_pending(), "another tool still asks");
}

#[tokio::test]
async fn deny_refuses_the_call() {
    let (wb, live) = workbench("default");
    let mut call = std::pin::pin!(create_bot(&wb));
    assert!(futures::poll!(call.as_mut()).is_pending());
    let request = open_ask(&live);
    wb.answer_approval(SESSION, &request, Decision::Deny, None, None, None)
        .expect("the answer");
    let refused = call.await.expect_err("denied");
    assert_eq!(refused.code, OrchCode::Declined);
    assert!(live.state().pending.is_empty());
}

#[tokio::test]
async fn bots_ask_in_auto_run_in_full_access_and_are_refused_in_plan() {
    let (wb, live) = workbench("auto");
    let mut call = std::pin::pin!(create_bot(&wb));
    assert!(futures::poll!(call.as_mut()).is_pending(), "Auto asks for a Reach tool");
    open_ask(&live);

    let (wb, live) = workbench("bypassPermissions");
    assert!(create_bot(&wb).await.is_ok(), "Full access runs it");
    assert!(live.state().pending.is_empty(), "without an ask");

    let (wb, _live) = workbench("plan");
    let refused = create_bot(&wb).await.expect_err("Plan refuses it");
    assert_eq!(refused.code, OrchCode::PlanMode);
}

#[tokio::test]
async fn a_look_tool_runs_without_an_ask_in_every_mode() {
    for mode in ["plan", "default", "acceptEdits", "auto", "bypassPermissions"] {
        let (wb, live) = workbench(mode);
        assert!(
            wb.gate_tool(SESSION, Server::App, "list_bots", &Value::Null)
                .await
                .is_ok()
        );
        assert!(live.state().pending.is_empty(), "{mode}");
    }
}

#[tokio::test]
async fn a_switch_to_a_mode_that_runs_the_tool_allows_the_open_ask() {
    let (wb, live) = workbench("default");
    let mut call = std::pin::pin!(create_bot(&wb));
    assert!(futures::poll!(call.as_mut()).is_pending());
    open_ask(&live);
    wb.allow_pending(SESSION, &live, PermissionMode::Auto)
        .expect("Auto still asks");
    assert!(futures::poll!(call.as_mut()).is_pending(), "Auto asks for it too");
    wb.allow_pending(SESSION, &live, PermissionMode::BypassPermissions)
        .expect("allowed");
    assert!(call.await.is_ok());
    assert!(live.state().pending.is_empty());
}

#[tokio::test]
async fn a_switch_to_plan_denies_the_open_ask() {
    let (wb, live) = workbench("default");
    let mut call = std::pin::pin!(create_bot(&wb));
    assert!(futures::poll!(call.as_mut()).is_pending());
    open_ask(&live);
    wb.allow_pending(SESSION, &live, PermissionMode::Plan).expect("denied");
    assert_eq!(call.await.expect_err("denied").code, OrchCode::Declined);
}

#[tokio::test]
async fn a_call_that_ends_closes_its_ask() {
    let (wb, live) = workbench("default");
    {
        let mut call = std::pin::pin!(create_bot(&wb));
        assert!(futures::poll!(call.as_mut()).is_pending());
        open_ask(&live);
    }
    assert!(
        live.state().pending.is_empty(),
        "the agent's call ended, so the ask is gone"
    );
    assert!(matches!(
        approvals(&wb).last(),
        Some(WbEvent::ApprovalResolved {
            decision: Decision::Expired,
            ..
        })
    ));
}
