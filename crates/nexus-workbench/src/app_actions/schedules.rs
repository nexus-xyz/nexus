//! The schedule actions: list them, open Settings › Schedules at one, turn them off, delete one. An agent never turns a
//! schedule on: that is the person's, in Settings. So `schedule.pause` has no undo (its undo would turn it on), and the
//! undo of `schedule.delete` (`schedule.restore`) puts the schedule back turned off.
//!
//! A schedule is on a project: the caller may touch it when [`Targets::project`] lets it touch that project.

use std::sync::Mutex;

use serde_json::{Map, Value, json};

use super::store::{bad, ids, ids_schema, text};
use super::window::WindowCommand;
use super::{Outcome, Step, Targets};
use crate::Workbench;
use crate::linked::{OrchCode, OrchError};
use crate::schedules::{Run, RunStatus, Schedule};
use crate::session_owner::SessionOwner;

/// The schedules a delete removed, under their undo token, for `schedule.restore`. Kept in memory, like the undos
/// themselves ([`super::undo`]): a restart forgets them.
static DELETED: Mutex<Vec<(String, SessionOwner, Schedule)>> = Mutex::new(Vec::new());
/// The most deletes kept for an undo: the oldest goes first.
const MAX_DELETED: usize = 50;

fn deleted() -> std::sync::MutexGuard<'static, Vec<(String, SessionOwner, Schedule)>> {
    DELETED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn list_args() -> Value {
    json!({"type": "object", "properties": {"project_id": {"type": "string", "description": "Only this project's."}},
        "additionalProperties": false})
}

pub(super) fn id_args() -> Value {
    json!({"type": "object", "properties": {"schedule_id": {"type": "string", "description": "An id from schedule.list."}},
        "required": ["schedule_id"], "additionalProperties": false})
}

pub(super) fn ids_args() -> Value {
    json!({"type": "object", "properties": {"schedule_ids": ids_schema("Schedule ids, from schedule.list.")},
        "required": ["schedule_ids"], "additionalProperties": false})
}

pub(super) fn restore_args() -> Value {
    json!({"type": "object", "properties": {"undo_token": {"type": "string",
        "description": "The token schedule.delete's undo step carries."}},
        "required": ["undo_token"], "additionalProperties": false})
}

/// Who added it: an agent's session, or the person.
pub fn added_by(schedule: &Schedule) -> &'static str {
    if schedule.created_by.is_some() {
        "agent"
    } else {
        "person"
    }
}

/// What the last run did: "started", "failed" or "skipped", with its time. None: it never ran.
fn last_run(run: Option<&Run>) -> Value {
    let Some(run) = run else {
        return Value::Null;
    };
    let status = match run.status {
        RunStatus::Started => "started",
        RunStatus::Failed => "failed",
        RunStatus::Skipped => "skipped",
    };
    json!({"at": run.at, "status": status, "note": run.note})
}

/// One schedule as `schedule.list` and `list_schedules` show it.
pub fn row(schedule: &Schedule) -> Value {
    json!({
        "id": schedule.id,
        "project_id": schedule.project_id,
        "title": schedule.title,
        "agent": schedule.agent,
        "permission_mode": schedule.permission_mode,
        "when": schedule.when,
        "enabled": schedule.enabled,
        "next_run_at": schedule.next_run_at,
        "added_by": added_by(schedule),
        "waits_for_person": schedule.waits_for_person(),
        "webhook": schedule.webhook,
        "moved_to_bot": schedule.moved.as_ref().map(|moved| moved.bot_id.clone()),
        "last_run": last_run(schedule.runs.first()),
        "made_by_newer_nexus": schedule.newer,
    })
}

/// The schedule `id`, on a project the caller may touch. With `gone_ok` (turning off), a schedule whose project is
/// closed or gone is found too: only a project the caller may not touch refuses it.
fn find(workbench: &Workbench, targets: &dyn Targets, id: &str, gone_ok: bool) -> Result<Schedule, OrchError> {
    let schedule = workbench
        .schedules()?
        .into_iter()
        .map(|view| view.schedule)
        .find(|schedule| schedule.id == id)
        .ok_or_else(|| bad(format!("No schedule has the id {id}.")))?;
    match targets.project(&schedule.project_id) {
        Ok(_) => Ok(schedule),
        Err(refused) if refused.code == OrchCode::NotYourSession || !gone_ok => Err(refused),
        Err(_) => Ok(schedule),
    }
}

pub(super) fn list(
    workbench: &Workbench,
    targets: &dyn Targets,
    args: &Map<String, Value>,
) -> Result<Outcome, OrchError> {
    let project = text(args, "project_id")?;
    let rows: Vec<Value> = workbench
        .schedules()?
        .iter()
        .map(|view| &view.schedule)
        .filter(|schedule| project.is_none_or(|project| schedule.project_id == project))
        .filter(|schedule| targets.project(&schedule.project_id).is_ok())
        .map(row)
        .collect();
    Ok(Outcome {
        result: json!({"schedules": rows, "turn_on": "Only the person turns a schedule on, in Settings › Schedules."}),
        undo: Vec::new(),
    })
}

/// `schedule.open`: Settings › Schedules, with the schedule at the top. The window opens the page even for an id it
/// does not list.
pub(super) fn open(_: &dyn Targets, args: &Map<String, Value>) -> Result<WindowCommand, OrchError> {
    let id = text(args, "schedule_id")?
        .map(str::trim)
        .filter(|id| !id.is_empty() && !id.contains(['#', '/', ' ']))
        .ok_or_else(|| bad("schedule_id is an id from schedule.list."))?;
    Ok(WindowCommand::OpenSettings {
        section: format!("schedules#{id}"),
    })
}

pub(super) fn pause(
    workbench: &Workbench,
    targets: &dyn Targets,
    args: &Map<String, Value>,
) -> Result<Outcome, OrchError> {
    let schedules = ids(args, "schedule_ids")?
        .iter()
        .map(|id| find(workbench, targets, id, true))
        .collect::<Result<Vec<_>, _>>()?;
    let mut changed = Vec::new();
    for schedule in schedules {
        let before = workbench.pause_schedule(&schedule.id).map_err(|error| {
            OrchError::new(
                OrchCode::Failed,
                format!("{} of the schedules turned off, then: {error}", changed.len()),
            )
        })?;
        if before.enabled {
            changed.push(schedule.id);
        }
    }
    // No undo: it would turn the schedules on, which only the person does.
    Ok(Outcome {
        result: json!({"changed": changed, "enabled": false}),
        undo: Vec::new(),
    })
}

/// `schedule.delete`: a schedule an agent added. One the person added goes through `schedule.delete_person`, which asks
/// the person first, as `cancel_schedule` leaves the person's own schedules to them.
pub(super) fn delete(
    workbench: &Workbench,
    targets: &dyn Targets,
    args: &Map<String, Value>,
) -> Result<Outcome, OrchError> {
    delete_one(workbench, targets, args, false)
}

/// `schedule.delete_person`: any schedule, once the person said yes on the card ([`delete_card`]).
pub(super) fn delete_person(
    workbench: &Workbench,
    targets: &dyn Targets,
    args: &Map<String, Value>,
) -> Result<Outcome, OrchError> {
    delete_one(workbench, targets, args, true)
}

/// What the person's card asks before `schedule.delete_person`, found before anything waits.
pub(super) fn delete_card(
    workbench: &Workbench,
    targets: &dyn Targets,
    args: &Map<String, Value>,
) -> Result<(String, String), OrchError> {
    let id = text(args, "schedule_id")?.ok_or_else(|| bad("schedule_id is required."))?;
    let schedule = find(workbench, targets, id, false)?;
    Ok((
        format!("Delete the schedule “{}”?", schedule.title),
        "It stops running and leaves Settings › Schedules. Undo brings it back, turned off.".to_string(),
    ))
}

fn delete_one(
    workbench: &Workbench,
    targets: &dyn Targets,
    args: &Map<String, Value>,
    confirmed: bool,
) -> Result<Outcome, OrchError> {
    let id = text(args, "schedule_id")?.ok_or_else(|| bad("schedule_id is required."))?;
    let schedule = find(workbench, targets, id, false)?;
    if !confirmed && schedule.created_by.is_none() {
        return Err(OrchError::new(
            OrchCode::NotYourSession,
            "The person added that schedule: delete it with schedule.delete_person, which asks them first, or turn \
             it off with schedule.pause.",
        ));
    }
    let (owner, _) = workbench.owned_schedule(&schedule.id)?;
    workbench.delete_schedule(&schedule.id)?;
    // This build holds only part of a schedule a newer Nexus wrote, so it cannot put it back whole.
    if schedule.newer {
        return Ok(Outcome {
            result: json!({"deleted": schedule.id, "title": schedule.title}),
            undo: Vec::new(),
        });
    }
    let token = format!("sd_{}", uuid::Uuid::new_v4().simple());
    {
        let mut kept = deleted();
        if kept.len() >= MAX_DELETED {
            kept.remove(0);
        }
        kept.push((token.clone(), owner, schedule.clone()));
    }
    Ok(Outcome {
        result: json!({"deleted": schedule.id, "title": schedule.title}),
        undo: vec![Step {
            id: "schedule.restore",
            args: json!({ "undo_token": token }),
        }],
    })
}

/// `schedule.restore`: only a token a delete gave, once, and only for the person whose it was. The schedule comes back
/// turned off ([`Workbench::restore_schedule`]).
pub(super) fn restore(
    workbench: &Workbench,
    targets: &dyn Targets,
    args: &Map<String, Value>,
) -> Result<Outcome, OrchError> {
    let token = text(args, "undo_token")?.ok_or_else(|| bad("undo_token is required."))?;
    let (owner, schedule) = deleted()
        .iter()
        .find(|(given, owner, _)| given == token && workbench.in_scope(owner))
        .map(|(_, owner, schedule)| (owner.clone(), schedule.clone()))
        .ok_or_else(|| bad("That undo_token is not one a schedule.delete gave, or it was used."))?;
    targets.project(&schedule.project_id)?;
    deleted().retain(|(given, _, _)| given != token);
    let view = workbench.restore_schedule(&owner, schedule)?;
    Ok(Outcome {
        result: json!({"restored": view.schedule.id, "title": view.schedule.title, "enabled": false}),
        undo: Vec::new(),
    })
}
