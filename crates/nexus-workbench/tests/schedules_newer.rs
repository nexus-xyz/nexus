//! Schedules a newer Nexus wrote: this build lists them, turns them off and deletes them, but never runs them. A pause
//! or a save here keeps the fields this build does not know.

use crate::support;

use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
use nexus_workbench::schedules::{NEWER, ScheduleInput, ScheduleView, When, elsewhere, newer};
use nexus_workbench::store::Store;
use serde_json::{Value, json};
use support::*;

fn input(project: &str) -> ScheduleInput {
    ScheduleInput {
        project_id: project.into(),
        title: Some("Nightly triage".into()),
        prompt: "Triage the new issues".into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::AcceptEdits,
        effort: None,
        via: Via::Subscription,
        worktree: true,
        repo: None,
        when: When::Interval { minutes: 60 },
        enabled: true,
        max_runs_per_day: None,
        catch_up: true,
        overlap: Default::default(),
        timeout_minutes: None,
    }
}

/// Who turned the schedule on, as the store keeps it (`Schedule::turned_on`).
fn turned_on() -> Value {
    json!({"at": 1_700_000_000_000_i64, "from": "settings"})
}

fn db(s: &Setup) -> rusqlite::Connection {
    rusqlite::Connection::open(s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"))
}

/// The schedule's stored JSON.
fn body(s: &Setup, id: &str) -> Value {
    let text: String = db(s)
        .query_row("select body from schedules where id = ?1", [id], |row| row.get(0))
        .unwrap_or_else(|e| panic!("{e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}"))
}

/// Writes what a newer Nexus would: `fields` set on top of the stored JSON.
fn write_as_newer(s: &Setup, id: &str, fields: &[(&str, Value)]) {
    let mut stored = body(s, id);
    for (key, value) in fields {
        stored[*key] = value.clone();
    }
    db(s)
        .execute(
            "update schedules set body = ?2 where id = ?1",
            rusqlite::params![id, stored.to_string()],
        )
        .unwrap_or_else(|e| panic!("{e}"));
}

fn listed(s: &Setup, id: &str) -> Option<ScheduleView> {
    s.workbench
        .schedules()
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .find(|view| view.schedule.id == id)
}

#[tokio::test]
async fn a_schedule_with_an_unknown_when_is_listed_paused_and_deleted_but_never_run() {
    let s = setup("schedule-newer-when", bounded());
    let view = s
        .workbench
        .save_schedule(None, input(&s.project), None)
        .unwrap_or_else(|e| panic!("{e}"));
    let id = view.schedule.id.clone();
    let due = view.schedule.next_run_at.unwrap_or_else(|| panic!("no next run"));
    let cron = json!({"kind": "cron", "expr": "0 9 * * 1", "zone": "Europe/Lisbon"});
    write_as_newer(&s, &id, &[("when", cron.clone()), ("turnedOn", turned_on())]);

    // Listed, with its title and state, and marked.
    let newer = listed(&s, &id).unwrap_or_else(|| panic!("hidden"));
    assert!(newer.schedule.newer);
    assert_eq!(newer.schedule.title, "Nightly triage");
    assert!(newer.schedule.enabled);

    // The tick never runs it, and leaves its JSON alone.
    let before = body(&s, &id);
    s.workbench.run_schedules(due + 1_000).await;
    assert!(s.workbench.threads().unwrap_or_default().is_empty());
    assert_eq!(body(&s, &id), before);

    // No Run now, no edit.
    assert_eq!(s.workbench.run_schedule_now(&id).await.err(), Some(NEWER.to_string()));
    assert_eq!(
        s.workbench.save_schedule(Some(&id), input(&s.project), None).err(),
        Some(NEWER.to_string())
    );

    // Turn off patches only `enabled` and the next run.
    let was = s.workbench.pause_schedule(&id).unwrap_or_else(|e| panic!("{e}"));
    assert!(was.enabled);
    let paused = body(&s, &id);
    assert_eq!(paused["enabled"], json!(false));
    assert_eq!(paused["nextRunAt"], Value::Null);
    assert_eq!(paused["when"], cron);
    assert_eq!(paused["turnedOn"], turned_on());
    assert!(!listed(&s, &id).is_some_and(|view| view.schedule.enabled));

    s.workbench.delete_schedule(&id).unwrap_or_else(|e| panic!("{e}"));
    assert!(listed(&s, &id).is_none());
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn unknown_fields_survive_a_pause_and_a_full_save() {
    let s = setup("schedule-newer-fields", bounded());
    let id = s
        .workbench
        .save_schedule(None, input(&s.project), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .schedule
        .id;
    let f4 = json!({"retries": 2, "notify": ["slack"]});
    write_as_newer(&s, &id, &[("turnedOn", turned_on()), ("f4", f4.clone())]);
    // This build reads the rest of it, so it stays a schedule it runs and edits.
    assert!(listed(&s, &id).is_some_and(|view| !view.schedule.newer));

    let mut edit = input(&s.project);
    edit.prompt = "Triage and label the new issues".into();
    s.workbench
        .save_schedule(Some(&id), edit, None)
        .unwrap_or_else(|e| panic!("{e}"));
    let saved = body(&s, &id);
    assert_eq!(saved["prompt"], json!("Triage and label the new issues"));
    assert_eq!((&saved["turnedOn"], &saved["f4"]), (&turned_on(), &f4));

    s.workbench.pause_schedule(&id).unwrap_or_else(|e| panic!("{e}"));
    let paused = body(&s, &id);
    assert_eq!(paused["enabled"], json!(false));
    assert_eq!((&paused["turnedOn"], &paused["f4"]), (&turned_on(), &f4));
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The read-only page, while another app owns the store, turns a newer Nexus's schedule off without dropping what it
/// cannot read, and deletes it.
#[tokio::test]
async fn the_read_only_page_turns_off_and_deletes_a_schedule_a_newer_nexus_wrote() {
    let s = setup("schedule-newer-elsewhere", bounded());
    let id = s
        .workbench
        .save_schedule(None, input(&s.project), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .schedule
        .id;
    write_as_newer(&s, &id, &[("when", json!({"kind": "cron"})), ("turnedOn", turned_on())]);
    let scope: String = db(&s)
        .query_row("select scope from schedules where id = ?1", [&id], |row| row.get(0))
        .unwrap_or_else(|e| panic!("{e}"));
    let here = Store::open(&s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        here.schedule(&id).unwrap_or_else(|e| panic!("{e}")).is_none(),
        "not read whole"
    );

    let who = elsewhere::Who {
        scope: &scope,
        sign_in: None,
    };
    elsewhere::pause(&here, who, &id).unwrap_or_else(|e| panic!("{e}"));
    let paused = body(&s, &id);
    assert_eq!(paused["enabled"], json!(false));
    assert_eq!(
        (&paused["when"], &paused["turnedOn"]),
        (&json!({"kind": "cron"}), &turned_on())
    );

    elsewhere::delete(&here, who, &id).unwrap_or_else(|e| panic!("{e}"));
    assert!(here.listed_schedule(&id).unwrap_or_else(|e| panic!("{e}")).is_none());
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A field in a new shape spoils only that field; a body that is not JSON at all still gives a row, turned off.
#[test]
fn a_row_this_build_cannot_read_keeps_what_it_can_pick_out() {
    let body = r#"{"title":" Weekly report ","agent":"someNewAgent","enabled":true,"createdBy":"t_1",
        "when":{"kind":"cron","expr":"0 9 * * 1"},"nextRunAt":5}"#;
    let picked = newer::read("s_1", "p_1", body);
    assert!(picked.newer);
    assert_eq!(
        (picked.id.as_str(), picked.project_id.as_str(), picked.title.as_str()),
        ("s_1", "p_1", "Weekly report")
    );
    assert_eq!(
        (picked.agent, picked.when, picked.enabled),
        (SessionAgent::Claude, When::Manual, true)
    );
    assert_eq!((picked.created_by.as_deref(), picked.next_run_at), (Some("t_1"), None));

    let broken = newer::read("s_2", "p_2", "not json");
    assert!(broken.newer && !broken.enabled);
    assert_eq!((broken.id.as_str(), broken.title.as_str()), ("s_2", newer::UNTITLED));
}
