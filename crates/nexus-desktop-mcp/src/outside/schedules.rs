//! The schedules tools an outside client calls (`nexus schedules`): list the scheduled sessions, run one now, and pause,
//! resume or delete one. They run on the store owner through [`Engine`], as Settings' schedules page does.
//!
//! A pause works for every granted client, a session's own processes included: turning a schedule off is always safe.
//! A resume, a Run now and a delete act as the person ([`person_acts`]), so a process that one of the app's sessions
//! started may not make one. An agent never turns a schedule on this way.

use nexus_remote::engine::Engine;
use nexus_workbench::event::Project;
use nexus_workbench::schedules::{Schedule, ScheduleInput, ScheduleView};
use serde_json::{Map, Value, json};

use super::grants::Scope;

pub const LIST: &str = "list_schedules";
pub const RUN: &str = "run_schedule";
pub const PAUSE: &str = "pause_schedule";
pub const RESUME: &str = "resume_schedule";
pub const DELETE: &str = "delete_schedule";

/// Whether `name` is a schedules tool that changes something, and so needs a grant that may act.
pub fn acts(name: &str) -> bool {
    matches!(name, RUN | PAUSE | RESUME | DELETE)
}

/// Whether `name` acts as the person: a process that one of the app's sessions started may not call it.
pub fn person_acts(name: &str) -> bool {
    matches!(name, RUN | RESUME | DELETE)
}

/// Runs a schedules tool on the store owner. None: `name` is not one.
pub async fn run(engine: &Engine, name: &str, args: &Map<String, Value>) -> Option<Result<Value, String>> {
    Some(match name {
        LIST => list(engine, args).await,
        RUN => run_now(engine, args).await,
        PAUSE => set_enabled(engine, args, false).await,
        RESUME => set_enabled(engine, args, true).await,
        DELETE => delete(engine, args).await,
        _ => return None,
    })
}

/// Every schedule, or one project's. An archived project's schedules are listed too: a schedule is never hidden.
async fn list(engine: &Engine, args: &Map<String, Value>) -> Result<Value, String> {
    let (_, projects, _) = engine.sessions().await?;
    let only = match args.get("project") {
        None | Some(Value::Null) => None,
        Some(Value::String(query)) => Some(super::tools::find_project(&projects, query)?.id.clone()),
        Some(_) => return Err("project must be a string.".into()),
    };
    let schedules = engine
        .schedules()
        .await?
        .into_iter()
        .filter(|view| only.as_ref().is_none_or(|id| view.schedule.project_id == *id))
        .map(|view| listed(view, &projects))
        .collect::<Vec<_>>();
    Ok(json!({"timeZone": iana_time_zone::get_timezone().ok(), "schedules": schedules}))
}

/// A schedule as `list_schedules` gives it: as Settings reads it, with its project's id, name and folder. `project` is
/// null when the project is gone.
pub fn listed(view: ScheduleView, projects: &[Project]) -> Value {
    let project = projects
        .iter()
        .find(|project| project.id == view.schedule.project_id)
        .map(|project| json!({"id": project.id, "name": project.name, "path": project.path}));
    let mut value = serde_json::to_value(view).unwrap_or_default();
    value["project"] = project.unwrap_or(Value::Null);
    value
}

fn id_arg(args: &Map<String, Value>) -> Result<String, String> {
    args.get("schedule_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "schedule_id is required: a schedule's id, from list_schedules.".into())
}

async fn find(engine: &Engine, id: &str) -> Result<ScheduleView, String> {
    engine
        .schedules()
        .await?
        .into_iter()
        .find(|view| view.schedule.id == id)
        .ok_or_else(|| format!("No schedule {id}."))
}

/// Run now, as Settings' button: a run outside its times, even while it is off, counted against the day's cap.
async fn run_now(engine: &Engine, args: &Map<String, Value>) -> Result<Value, String> {
    let id = id_arg(args)?;
    let thread = engine.schedule_run(&id).await?;
    Ok(json!({"scheduleId": id, "session": {"id": thread.id, "title": thread.title}}))
}

/// Turns the schedule off or on and changes nothing else. A schedule already so is answered as it is.
async fn set_enabled(engine: &Engine, args: &Map<String, Value>, on: bool) -> Result<Value, String> {
    let id = id_arg(args)?;
    let view = find(engine, &id).await?;
    if view.schedule.enabled == on {
        return Ok(json!({"schedule": view, "changed": false}));
    }
    let saved = engine.schedule_save(Some(id), toggled(&view.schedule, on)?).await?;
    Ok(json!({"schedule": saved, "changed": true}))
}

/// `schedule`'s own input with `enabled` set to `on`. Read through its saved form, so a field a later input adds keeps
/// its saved value.
pub fn toggled(schedule: &Schedule, on: bool) -> Result<ScheduleInput, String> {
    let mut value = serde_json::to_value(schedule).map_err(|error| error.to_string())?;
    value["enabled"] = json!(on);
    serde_json::from_value(value).map_err(|error| format!("The schedule did not read: {error}"))
}

async fn delete(engine: &Engine, args: &Map<String, Value>) -> Result<Value, String> {
    let id = id_arg(args)?;
    engine.schedule_delete(id.clone()).await?;
    Ok(json!({"deleted": id}))
}

/// The schedules tools a grant of `scope` may call.
pub fn definitions(scope: Scope) -> Vec<Value> {
    let id = json!({"schedule_id": {"type": "string", "description": "A schedule's id (s_…), from list_schedules."}});
    let by_id = json!({"type": "object", "properties": id, "required": ["schedule_id"], "additionalProperties": false});
    let mut tools = vec![json!({
        "name": LIST,
        "title": "List scheduled sessions",
        "description": "Lists the scheduled sessions of Nexus for desktop, every project's: each one's id, title, \
                        prompt, project, agent, model, permissionMode, when, enabled, nextRunAt (epoch ms), \
                        maxRunsPerDay, runsOnDay, createdBy (the session whose agent added it) and runs (newest first: \
                        at, trigger, status, threadId, note). timeZone names the zone the times are local to. Not \
                        Gateway routines.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "project": {"type": "string", "description": "Only this project: its id, folder, GitHub owner/repo or name."}
            },
            "additionalProperties": false
        },
        "annotations": {"readOnlyHint": true, "openWorldHint": false}
    })];
    if scope == Scope::Act {
        tools.extend([
            json!({
                "name": RUN,
                "title": "Run a schedule now",
                "description": "Starts a session from the schedule now, even while it is off. It counts against the \
                                schedule's daily cap, and is refused past it. Not from a session's own process.",
                "inputSchema": by_id.clone(),
                "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false}
            }),
            json!({
                "name": PAUSE,
                "title": "Pause a schedule",
                "description": "Turns a schedule off: it starts no session at its times until the person turns it on \
                                again. Anything else stays.",
                "inputSchema": by_id.clone(),
                "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
            }),
            json!({
                "name": RESUME,
                "title": "Turn a schedule on",
                "description": "Turns a schedule on again. Only the person does this: a session's own process is \
                                refused.",
                "inputSchema": by_id.clone(),
                "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
            }),
            json!({
                "name": DELETE,
                "title": "Delete a schedule",
                "description": "Deletes a schedule and its run history. The sessions it started stay. Not from a \
                                session's own process.",
                "inputSchema": by_id,
                "annotations": {"readOnlyHint": false, "destructiveHint": true, "idempotentHint": true, "openWorldHint": false}
            }),
        ]);
    }
    tools
}

#[cfg(test)]
#[path = "schedules_tests.rs"]
mod tests;
