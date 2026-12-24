use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use nexus_workbench::api::{AgentInfo, Api, Machine};
use nexus_workbench::event::{SessionAgent, Usage};
use nexus_workbench::schedules::Schedule;
use nexus_workbench::store::Store;
use nexus_workbench::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Workbench};

use super::*;

type Boxed<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// A store owner with no agents: the schedules tools run on its store, and nothing starts.
struct NoAgents;

impl Host for NoAgents {
    fn launch(&self, _: LaunchRequest) -> Boxed<nexus_workbench::Result<Launch>> {
        Box::pin(async { Err("No agent runs in this fixture.".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> Boxed<bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
}

impl Machine for NoAgents {
    fn tool_path(&self) -> String {
        String::new()
    }
    fn home(&self) -> nexus_workbench::Result<std::path::PathBuf> {
        Err("No home in this fixture.".into())
    }
    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        AgentInfo {
            agent,
            path: None,
            version: None,
            models: None,
            problem: None,
        }
    }
    fn subscriptions_allowed(&self) -> Boxed<bool> {
        Box::pin(async { false })
    }
}

/// A schedule on project `project` (no project of that id is open: it is closed or gone).
fn schedule(id: &str, project: &str, enabled: bool, created_by: Option<&str>) -> Schedule {
    serde_json::from_value(json!({
        "id": id, "projectId": project, "title": "Triage", "prompt": "Triage the new issues",
        "agent": "claude", "model": "opus", "permissionMode": "acceptEdits", "effort": null, "via": "nexus",
        "worktree": false, "when": {"kind": "interval", "minutes": 60}, "enabled": enabled,
        "maxRunsPerDay": 3, "catchUp": false, "createdAt": 1, "createdBy": created_by, "anchor": 1,
        "nextRunAt": if enabled { json!(5) } else { Value::Null }, "day": 0, "runsOnDay": 0, "runs": [],
        "webhook": false
    }))
    .expect("a schedule")
}

/// An engine over an in-memory store that holds `schedules`.
fn engine(schedules: &[Schedule]) -> Engine {
    let store = Store::in_memory().expect("a store");
    let config = Config::default();
    for schedule in schedules {
        store.save_schedule(&config.scope, schedule).expect("saved");
    }
    let workbench = Workbench::new(store, Arc::new(NoAgents), config).expect("a workbench");
    Engine::here(Arc::new(Api::new(workbench, Arc::new(NoAgents))))
}

fn args(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

async fn enabled(engine: &Engine) -> Vec<(String, bool)> {
    let mut all: Vec<(String, bool)> = engine
        .schedules()
        .await
        .expect("schedules")
        .into_iter()
        .map(|view| (view.schedule.id, view.schedule.enabled))
        .collect();
    all.sort();
    all
}

/// Invariant 2: outside access never turns a schedule on. Every tool any grant may call, and every app action, is
/// called on a schedule that is off, from the person and from a session: the schedule is still off after each.
#[tokio::test]
async fn no_outside_call_turns_a_schedule_on() {
    let engine = engine(&[
        schedule("s_off", "gone", false, None),
        schedule("s_agent", "gone", false, Some("t_agent")),
    ]);
    let ids = json!(["s_off", "s_agent"]);
    let mut calls: Vec<(String, Map<String, Value>)> = Vec::new();
    for from_session in [false, true] {
        for id in ["s_off", "s_agent"] {
            let schedule_args = json!({"schedule_id": id, "schedule_ids": ids});
            for tool in super::super::tools::definitions(Scope::Act, true) {
                let mut call = args(schedule_args.clone());
                call.insert(FROM_SESSION_ARG.into(), json!(from_session));
                calls.push((tool["name"].as_str().unwrap_or_default().to_string(), call));
            }
            for action in nexus_workbench::app_actions::find_outside(None).iter() {
                let mut call = args(json!({"id": action.id, "args": schedule_args}));
                call.insert(FROM_SESSION_ARG.into(), json!(from_session));
                calls.push((super::super::tools::DO.to_string(), call));
            }
        }
    }
    assert!(calls.len() > 20, "the catalog and the tools were read");
    let mut answered = Vec::new();
    for (name, call) in &calls {
        let answer = tokio::time::timeout(
            Duration::from_secs(5),
            super::super::tools::run(&engine, name, call, true),
        )
        .await;
        if let Ok(Some(Ok(_))) = answer {
            answered.push(format!(
                "{name} {}",
                call.get("id").and_then(Value::as_str).unwrap_or_default()
            ));
        }
        for (id, on) in enabled(&engine).await {
            assert!(!on, "{name} {call:?} turned {id} on");
        }
    }
    // The calls reached the store: the app's own schedule actions and the tools ran.
    for reached in ["do_app_action schedule.list", "list_schedules ", "pause_schedule "] {
        assert!(answered.iter().any(|done| done == reached), "{reached}: {answered:?}");
    }
}

/// Run now from outside runs only a schedule that is on: one that is off waits for the person.
#[tokio::test]
async fn run_now_refuses_a_schedule_that_is_off() {
    let engine = engine(&[schedule("s_off", "gone", false, Some("t_agent"))]);
    let refused = run(&engine, RUN, &args(json!({"schedule_id": "s_off"})))
        .await
        .expect("a schedules tool")
        .expect_err("refused");
    assert!(refused.contains("is off"), "{refused}");
    assert_eq!(enabled(&engine).await, [("s_off".to_string(), false)]);
}

/// A pause turns off a schedule whose project is closed or gone: a full save would refuse it there.
#[tokio::test]
async fn pause_works_on_a_closed_project() {
    let engine = engine(&[schedule("s_on", "closed", true, None)]);
    let paused = run(&engine, PAUSE, &args(json!({"schedule_id": "s_on"})))
        .await
        .expect("a schedules tool")
        .expect("paused");
    assert_eq!(paused["changed"], true);
    assert_eq!(enabled(&engine).await, [("s_on".to_string(), false)]);
}

/// A session's process deletes a schedule an agent added, never one the person added, by either path. The person
/// deletes either.
#[tokio::test]
async fn a_session_deletes_only_what_an_agent_added() {
    let engine = engine(&[
        schedule("s_person", "gone", true, None),
        schedule("s_agent", "gone", false, Some("t_agent")),
    ]);
    let delete = |id: &str, from_session: bool| {
        let mut call = args(json!({"schedule_id": id}));
        call.insert(FROM_SESSION_ARG.into(), json!(from_session));
        call
    };
    let refused = run(&engine, DELETE, &delete("s_person", true))
        .await
        .expect("a schedules tool")
        .expect_err("refused");
    assert_eq!(refused, PERSON_ADDED);
    let mut through_action = args(json!({"id": "schedule.delete", "args": {"schedule_id": "s_person"}}));
    through_action.insert(FROM_SESSION_ARG.into(), json!(true));
    let refused = super::super::tools::run(&engine, super::super::tools::DO, &through_action, false)
        .await
        .expect("an app action")
        .expect_err("refused");
    assert_eq!(refused, PERSON_ADDED);
    assert_eq!(enabled(&engine).await.len(), 2);

    run(&engine, DELETE, &delete("s_agent", true))
        .await
        .expect("a schedules tool")
        .expect("deleted");
    run(&engine, DELETE, &delete("s_person", false))
        .await
        .expect("a schedules tool")
        .expect("deleted");
    assert!(enabled(&engine).await.is_empty());
}

/// A listed schedule names its project, and says null when the project is gone rather than leave it out.
#[test]
fn a_listed_schedule_names_its_project_or_null() {
    let project = |id: &str| -> Project {
        serde_json::from_value(json!({"id": id, "name": "web", "path": "/code/web", "addedAt": 0})).expect("a project")
    };
    let view = |project_id: &str| ScheduleView {
        schedule: schedule("s_1", project_id, true, None),
        webhook_url: None,
    };
    let listed_in = listed(view("p1"), &[project("p1")]);
    assert_eq!(
        listed_in["project"],
        json!({"id": "p1", "name": "web", "path": "/code/web"})
    );
    assert_eq!(listed_in["id"], "s_1");
    let orphan = listed(view("gone"), &[project("p1")]);
    assert_eq!(orphan["project"], Value::Null);
    assert_eq!(orphan["id"], "s_1");
}
