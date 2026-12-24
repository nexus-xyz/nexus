//! The core protocol's calls on schedules, with the stand-in agents: a run by the person, once for each key; what a
//! change keeps; and the schedules that this build must not run.

use crate::api::api_for;
use crate::support;

use nexus_protocol::error::ErrorObject;
use nexus_protocol::schedules::{AddScheduleArgs, Schedule, UpdateScheduleArgs};
use nexus_workbench::api::Api;
use nexus_workbench::schedules::seen_schedules;
use serde_json::{Value, json};
use support::*;

fn api(s: &Setup) -> Api {
    api_for(s.workbench.clone(), s.root.join("home"))
}

fn add(s: &Setup, more: Value) -> AddScheduleArgs {
    let mut args = json!({"project": s.project, "prompt": "Triage the new issues", "when": {"kind": "interval",
        "minutes": 60}, "agent": "claude", "mode": "acceptEdits", "provider": "subscription:claude:own",
        "idempotencyKey": "k"});
    for (field, value) in more.as_object().expect("fields") {
        args[field] = value.clone();
    }
    serde_json::from_value(args).expect("arguments")
}

async fn added(s: &Setup, api: &Api, more: Value) -> Schedule {
    api.add_schedule(add(s, more))
        .await
        .map_err(|error| format!("{error:?}"))
        .expect("added")
}

async fn update(api: &Api, id: &str, change: Value) -> Result<Schedule, String> {
    let mut args = change;
    args["schedule"] = json!(id);
    args["idempotencyKey"] = json!("k");
    let args: UpdateScheduleArgs = serde_json::from_value(args).expect("arguments");
    api.update_schedule(args).await.map_err(|error| format!("{error:?}"))
}

/// Writes `field` into the stored schedule, as another build of Nexus does.
fn write(s: &Setup, id: &str, field: &str, value: Value) {
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("the store");
    let body: String = db
        .query_row("select body from schedules where id = ?1", [id], |row| row.get(0))
        .expect("a schedule");
    let mut body: Value = serde_json::from_str(&body).expect("JSON");
    body[field] = value;
    db.execute(
        "update schedules set body = ?2 where id = ?1",
        rusqlite::params![id, body.to_string()],
    )
    .expect("written");
}

fn at_fault(refused: Result<impl std::fmt::Debug, ErrorObject>) -> Option<String> {
    refused.expect_err("a refusal").param
}

async fn ends(s: Setup) {
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn a_run_asked_for_twice_with_one_key_is_one_session() {
    let s = setup("schedule-words-run", bounded());
    let api = api(&s);
    let id = added(&s, &api, json!({"enabled": false})).await.id;
    let first = api.start_schedule(id.clone(), "one").await.expect("a run");
    wait_for(&s.workbench, &first, |events| turn_ends(events).len() == 1).await;
    assert_eq!(api.start_schedule(id.clone(), "one").await.expect("the same"), first);
    assert_eq!(s.workbench.threads().expect("sessions").len(), 1);

    let seen = api.get_schedule(id).await.expect("the schedule").schedule;
    assert!(
        seen.runs.iter().all(|run| run.session.as_ref() == Some(&first)),
        "{seen:?}"
    );
    ends(s).await;
}

#[tokio::test]
async fn a_change_keeps_what_it_leaves_out() {
    let s = setup("schedule-words-change", bounded());
    let api = api(&s);
    let before = added(
        &s,
        &api,
        json!({"model": "opus", "effort": "high", "timeoutMinutes": 5}),
    )
    .await;
    let after = update(&api, &before.id, json!({"title": "Triage"}))
        .await
        .expect("changed");
    let expected = Schedule {
        title: "Triage".into(),
        ..before.clone()
    };
    assert_eq!(after, expected);
    // `default` and 0 take away what the schedule has.
    let after = update(&api, &before.id, json!({"model": "default", "timeoutMinutes": 0}))
        .await
        .expect("changed");
    assert_eq!((after.model, after.timeout_minutes), (None, None));
    assert_eq!(after.effort.as_deref(), Some("high"));
    ends(s).await;
}

/// A newer Nexus wrote it: this build shows no times it cannot read, turns it off and deletes it.
#[tokio::test]
async fn a_newer_schedule_is_only_turned_off_or_deleted() {
    let s = setup("schedule-words-newer", bounded());
    let api = api(&s);
    let id = added(&s, &api, json!({})).await.id;
    write(&s, &id, "when", json!({"kind": "cron", "expr": "0 9 * * 1"}));
    let seen = seen_schedules(&s.workbench).expect("schedules").remove(0);
    assert!(seen.newer && seen.enabled && seen.when.is_none(), "{seen:?}");
    assert_eq!(
        at_fault(api.start_schedule(id.clone(), "k").await).as_deref(),
        Some("schedule")
    );
    assert_eq!(
        at_fault(api.change_schedule_webhook(id.clone(), true).await).as_deref(),
        Some("schedule")
    );
    assert!(update(&api, &id, json!({"title": "Mine"})).await.is_err());
    let off = update(&api, &id, json!({"enabled": false})).await.expect("off");
    assert!(!off.enabled && off.newer, "{off:?}");
    api.remove_schedule(id).await.expect("deleted");
    assert!(s.workbench.schedules().expect("schedules").is_empty());
    ends(s).await;
}

/// A local bot runs it now. On here, it would run twice.
#[tokio::test]
async fn a_schedule_that_moved_to_a_bot_cannot_run_here() {
    let s = setup("schedule-words-moved", bounded());
    let api = api(&s);
    let id = added(&s, &api, json!({"enabled": false})).await.id;
    write(
        &s,
        &id,
        "moved",
        json!({"botId": "bot_1", "triggerId": "tr_1", "at": 1_700_000_000_000_i64}),
    );
    let seen = seen_schedules(&s.workbench).expect("schedules").remove(0);
    assert_eq!(seen.moved_to_bot.as_deref(), Some("bot_1"));
    assert!(update(&api, &id, json!({"enabled": true})).await.is_err());
    assert_eq!(
        at_fault(api.start_schedule(id.clone(), "k").await).as_deref(),
        Some("schedule")
    );
    assert_eq!(at_fault(api.remove_schedule(id).await).as_deref(), Some("schedule"));
    assert!(s.workbench.threads().expect("sessions").is_empty());
    ends(s).await;
}
