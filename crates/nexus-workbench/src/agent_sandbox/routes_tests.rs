use super::*;
use crate::agent_switch::AgentSwitch;
use crate::event::{ThreadSummary, Usage, Via};
use crate::linked::cloud::{ChildTransport, CloudChild, Placement};
use crate::linked::handoff::HandOff;
use crate::schedules::{When, agents::AgentSchedule};
use crate::store::{Store, ThreadRecord};
use crate::{Config, Emit, Host, Launch, LaunchRequest, OrchCode, OrchError, ProcessEnd, StartChild, Workbench};
use futures::future::BoxFuture;
use serde_json::json;
use std::sync::Arc;

struct Offline;

impl Host for Offline {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
        Box::pin(async { Err("Fixture has no agent process.".into()) })
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }

    fn emit(&self, _: Emit) {}

    fn session_choice_identity(&self) -> Option<String> {
        Some("fixture-owner".into())
    }
}

fn fixture(folder: &std::path::Path, caller: SessionAgent) -> Workbench {
    let store = Store::in_memory().expect("fixture store");
    let project = store.add_project(folder, 1).expect("fixture project");
    store.set_claude_trust(&project.id, true).expect("trusted fixture");
    for (id, agent, parent) in [
        ("caller", caller, Some("parent")),
        ("parent", SessionAgent::Nexus, None),
        ("child", SessionAgent::Nexus, Some("caller")),
        ("peer", SessionAgent::Nexus, None),
    ] {
        let summary: ThreadSummary = serde_json::from_value(json!({
            "id":id, "projectId":project.id, "title":id, "agent":agent, "parentThreadId":parent,
            "model":null, "permissionMode":"default","via":"nexus","status":"idle","costUsd":0.,
            "nexusSessions":[],"createdAt":1,"updatedAt":1,"archived":false,"orchestration":true
        }))
        .expect("summary");
        store
            .insert_thread(&ThreadRecord {
                summary,
                native_id: "unused".into(),
                native_started: false,
                scope: "fixture".into(),
                fork_from: None,
                seed: None,
                automatic_title: false,
                delivered_seq: 0,
                halt: None,
            })
            .expect("fixture session");
        store.set_owner_identity(id, "fixture-owner").expect("fixture owner");
    }
    store
        .insert_cloud_child(&CloudChild {
            id: "cs_fixture".into(),
            parent_id: "caller".into(),
            key: "one".into(),
            title: "Cloud child".into(),
            agent: SessionAgent::Nexus,
            model: None,
            repo: None,
            depth: 1,
            created_at: 1,
            delivered_seq: 0,
            delivered_end: false,
        })
        .expect("saved cloud child");
    Workbench::new(
        store,
        Arc::new(Offline),
        Config {
            scope: "fixture".into(),
            ..Config::default()
        },
    )
    .expect("workbench")
}

#[tokio::test]
async fn sandbox_policy_gates_nexus_routes_without_blocking_reports() {
    const CASE: &str = "NEXUS_TEST_SANDBOX_ROUTES";
    let Some(case) = std::env::var_os(CASE) else {
        for case in ["sandboxed", "exempt", "no-hook"] {
            let result = crate::process::command(std::env::current_exe().expect("test executable"))
                .args([
                    "sandbox_policy_gates_nexus_routes_without_blocking_reports",
                    "--nocapture",
                ])
                .env(CASE, case)
                .output()
                .expect("isolated fixture");
            assert!(
                result.status.success(),
                "{case}: {} {}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
        }
        return;
    };
    if case != "no-hook" {
        install(
            |_, _, _, _| Ok(None),
            |agent, _| match agent {
                SessionAgent::Claude => Policy::Desktop,
                _ => Policy::Exempt,
            },
        );
    }
    let agent = if case == "exempt" {
        SessionAgent::Codex
    } else {
        SessionAgent::Claude
    };
    let folder = tempfile::tempdir().expect("fixture folder");
    let wb = fixture(folder.path(), agent);
    let sandboxed = case == "sandboxed";

    wb.report_to_parent("caller", "Build finished.")
        .expect("report to Nexus parent");
    let reports = wb.reader().linked_reports("caller").expect("queued report");
    assert_eq!(reports[0].text, "Build finished.");
    wb.reach("parent", "caller").expect("Nexus parent can reach its child");

    let child = StartChild {
        agent: SessionAgent::Nexus,
        prompt: "A task".into(),
        title: None,
        model: None,
        effort: None,
        permission_mode: None,
        key: None,
        project: None,
        repo: None,
    };
    let schedule = AgentSchedule {
        prompt: "A task".into(),
        title: None,
        when: When::Manual,
        agent: Some(SessionAgent::Nexus),
        model: None,
        permission_mode: None,
        max_runs_per_day: None,
        catch_up: None,
    };
    let handoff = HandOff {
        agent: SessionAgent::Nexus,
        prompt: "A task".into(),
        title: None,
        model: None,
        effort: None,
    };
    let switch = AgentSwitch {
        expected_agent: agent,
        agent: SessionAgent::Nexus,
        model: None,
        effort: None,
        via: Via::Nexus,
        account: None,
        fast: false,
    };
    let grant = crate::orchestra::Grant::new();
    let checks = [
        (
            "start tool",
            wb.request_placed_start("caller", child.clone(), Placement::default(), None, &grant, None)
                .await
                .map(drop),
        ),
        ("local start", wb.start_child("caller", child.clone()).await.map(drop)),
        (
            "cloud start",
            wb.start_child_on("caller", child, ChildTransport::Gateway)
                .await
                .map(drop),
        ),
        (
            "peer message",
            wb.message_session("caller", "peer", "A task").await.map(drop),
        ),
        (
            "child message",
            wb.message_child("caller", "child", "A task").await.map(drop),
        ),
        (
            "interrupt and send",
            wb.send_to_session_with_timing(
                "caller",
                "child",
                "A task",
                None,
                crate::linked::MessageTiming::Interrupt,
                None,
            )
            .await
            .map(drop),
        ),
        (
            "edit message",
            wb.edit_message(
                "caller",
                "child",
                1,
                crate::linked::outbox::MessageEdit::Rewrite("Changed".into()),
            ),
        ),
        (
            "cloud message",
            wb.message_cloud_child("caller", "cs_fixture", "A task").await,
        ),
        ("stop", wb.stop_child("caller", "child").map(drop)),
        (
            "stop cloud child",
            wb.stop_cloud_child("caller", "cs_fixture").await.map(drop),
        ),
        ("archive", wb.archive_session("caller", Some("child")).map(drop)),
        ("schedule", wb.schedule_for("caller", schedule).await.map(drop)),
        (
            "switch",
            wb.switch_agent("caller", switch).await.map(drop).map_err(|message| {
                if message.starts_with("Nexus agents are not available") {
                    OrchError::new(OrchCode::Sandboxed, message)
                } else {
                    message.into()
                }
            }),
        ),
        ("handoff", wb.hand_off("caller", handoff).await.map(drop)),
    ];
    let incoming = fixture(folder.path(), agent);
    incoming
        .message_child("parent", "caller", "Thanks.")
        .await
        .expect("Nexus can message its child");
    for (route, result) in checks {
        assert_eq!(
            result
                .as_ref()
                .err()
                .is_some_and(|error| error.code == OrchCode::Sandboxed),
            sandboxed,
            "{case:?} {route}: {result:?}"
        );
    }
}
