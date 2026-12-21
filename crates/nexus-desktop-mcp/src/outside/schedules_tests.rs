use super::*;

fn schedule(project: &str) -> Schedule {
    serde_json::from_value(json!({
        "id": "s_1", "projectId": project, "title": "Triage", "prompt": "Triage the new issues",
        "agent": "claude", "model": "opus", "permissionMode": "acceptEdits", "effort": null, "via": "nexus",
        "worktree": false, "when": {"kind": "weekly", "days": [1, 4], "minute": 540}, "enabled": true,
        "maxRunsPerDay": 3, "catchUp": false, "createdAt": 1, "createdBy": "t_agent", "anchor": 1,
        "nextRunAt": 5, "day": 0, "runsOnDay": 0, "runs": [], "webhook": false
    }))
    .expect("a schedule")
}

fn project(id: &str) -> Project {
    serde_json::from_value(json!({"id": id, "name": "web", "path": "/code/web", "addedAt": 0})).expect("a project")
}

/// A pause or a resume changes only `enabled`: the prompt, agent, mode, times and cap stay as saved.
#[test]
fn a_toggle_keeps_everything_but_enabled() {
    let saved = schedule("p1");
    let off = toggled(&saved, false).expect("toggled");
    assert!(!off.enabled);
    let on = toggled(&saved, true).expect("toggled");
    assert_eq!(ScheduleInput { enabled: true, ..off }, on);
    assert_eq!(on.title.as_deref(), Some("Triage"));
    assert_eq!(on.model.as_deref(), Some("opus"));
    assert_eq!(on.when, saved.when);
    assert_eq!(on.max_runs_per_day, Some(3));
    assert!(!on.worktree && !on.catch_up);
}

/// A listed schedule names its project, and says null when the project is gone rather than leave it out.
#[test]
fn a_listed_schedule_names_its_project_or_null() {
    let view = |project_id: &str| ScheduleView {
        schedule: schedule(project_id),
        webhook_url: None,
    };
    let listed_in = listed(view("p1"), &[project("p1")]);
    assert_eq!(
        listed_in["project"],
        json!({"id": "p1", "name": "web", "path": "/code/web"})
    );
    assert_eq!(listed_in["id"], "s_1");
    assert_eq!(listed_in["enabled"], true);
    let orphan = listed(view("gone"), &[project("p1")]);
    assert_eq!(orphan["project"], Value::Null);
    assert_eq!(orphan["id"], "s_1");
}
