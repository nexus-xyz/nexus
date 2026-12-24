//! Schedules beyond the shared scenario: who may change them, where the webhook's token is, and what a watch hears of
//! changes that no call made.

use nexus_protocol::conformance::AsyncTarget;
use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
use nexus_workbench::schedules::{Overlap, ScheduleInput, When};
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame, host, made};

async fn project(host: &mut Host) -> String {
    host.install_claude();
    let folder = host.vars()["folder"].clone();
    let args = json!({"folder": folder, "picked": true, "idempotencyKey": "project"});
    let added = call(host, "addProject", args).await;
    let id = added["ok"]["project"]["id"].as_str();
    id.unwrap_or_else(|| panic!("a project, not {added}")).to_owned()
}

async fn added(host: &mut Host, project: &str) -> String {
    let args = json!({"project": project, "prompt": "Go", "when": {"kind": "manual"}, "agent": "claude",
        "mode": "plan", "provider": "nexus", "idempotencyKey": "schedule"});
    let added = call(host, "addSchedule", args).await;
    let id = added["ok"]["schedule"]["id"].as_str();
    id.unwrap_or_else(|| panic!("a schedule, not {added}")).to_owned()
}

/// What an agent holds opens no connection, so it cannot add a schedule that runs with no yes of the person.
#[test]
fn an_agents_own_tokens_get_no_schedules() {
    on_a_still_clock(async {
        let mut host = made(&["a"], json!({})).await;
        for token in host.sessions["a"].holds_tokens() {
            host.connect().await;
            host.send(json!({"hello": {"protocol": 2, "token": token}})).await;
            let refused = frame(&mut host).await;
            assert_eq!(refused["error"]["code"], "invalid_token", "{refused}");
        }
    });
}

/// A kept answer would hold the token on the disk. The call has no key, so each one makes another token.
#[test]
fn a_webhooks_token_is_in_one_answer_only() {
    on_a_still_clock(async {
        let mut host = host(&[], json!({})).await;
        let project = project(&mut host).await;
        let id = added(&mut host, &project).await;
        let on = json!({"schedule": id, "on": true, "idempotencyKey": "same"});
        let mut tokens = Vec::new();
        for _ in 0..2 {
            let answer = call(&mut host, "setScheduleWebhook", on.clone()).await;
            let token = answer["ok"]["webhook"]["token"].as_str();
            tokens.push(token.unwrap_or_else(|| panic!("a token, not {answer}")).to_owned());
        }
        assert_ne!(tokens[0], tokens[1]);
        for (name, args) in [("listSchedules", json!({})), ("getSchedule", json!({"schedule": id}))] {
            let answer = call(&mut host, name, args).await.to_string();
            assert!(answer.contains("/run"), "{answer}");
            assert!(!tokens.iter().any(|token| answer.contains(token.as_str())), "{answer}");
        }
    });
}

/// The older calls, an agent's tool and a run change schedules too.
#[test]
fn a_watch_hears_of_what_no_call_of_its_app_changed() {
    on_a_still_clock(async {
        let mut host = host(&[], json!({})).await;
        let project = project(&mut host).await;
        assert!(call(&mut host, "watchSchedules", json!({})).await["ok"]["sub"].is_u64());
        assert_eq!(frame(&mut host).await["payload"]["reset"], true);
        let workbench = host.server.api.workbench().clone();
        let input = ScheduleInput {
            project_id: project.clone(),
            title: None,
            prompt: "Go".into(),
            agent: SessionAgent::Claude,
            model: None,
            permission_mode: PermissionMode::Plan,
            effort: None,
            via: Via::Nexus,
            worktree: true,
            repo: None,
            when: When::Manual,
            enabled: false,
            max_runs_per_day: None,
            catch_up: true,
            overlap: Overlap::Skip,
            timeout_minutes: None,
        };
        let saved = workbench.save_schedule(None, input, Some("a".into())).expect("saved");
        host.advance(1000).await;
        let push = frame(&mut host).await;
        let schedule = &push["payload"]["schedules"][0];
        assert_eq!(schedule["id"], json!(saved.schedule.id), "{push}");
        assert_eq!(schedule["createdBy"], "a", "{push}");
        assert_eq!(schedule["waitsForPerson"], true, "{push}");

        let rename = json!({"project": project, "name": "Site", "idempotencyKey": "rename"});
        let renamed = call(&mut host, "updateProject", rename).await;
        assert!(renamed["ok"].is_object(), "{renamed}");
        host.advance(1000).await;
        let push = frame(&mut host).await;
        assert_eq!(push["payload"]["schedules"][0]["projectName"], "Site", "{push}");

        let remove = json!({"project": project, "idempotencyKey": "remove"});
        let removed = call(&mut host, "removeProject", remove).await;
        assert!(removed["ok"].is_object(), "{removed}");
        host.advance(1000).await;
        let push = frame(&mut host).await;
        assert_eq!(push["payload"]["removed"], json!([saved.schedule.id]), "{push}");
    });
}

/// Every schedule call needs one that this computer keeps, and says so in the same way.
#[test]
fn a_schedule_that_is_not_there_is_refused() {
    on_a_still_clock(async {
        let mut host = host(&[], json!({})).await;
        for (index, name) in [
            "getSchedule",
            "updateSchedule",
            "deleteSchedule",
            "runSchedule",
            "setScheduleWebhook",
        ]
        .into_iter()
        .enumerate()
        {
            let key = format!("k{index}");
            let mut args = json!({"schedule": "never", "idempotencyKey": key});
            if name == "setScheduleWebhook" {
                args["on"] = Value::Bool(true);
            }
            let refused = call(&mut host, name, args).await;
            assert_eq!(refused["error"]["param"], "schedule", "{name}: {refused}");
        }
    });
}
