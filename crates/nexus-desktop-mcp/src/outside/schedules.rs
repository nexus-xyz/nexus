//! The schedules tools an outside client calls (`nexus schedules`): list the scheduled sessions, run one that is on, turn
//! one off, or delete one. They run on the store owner through [`Engine`], as Settings' schedules page does.
//!
//! Outside access never turns a schedule on: no tool here, and no app action, sets `enabled`. A process the socket names
//! is not proof that a person is at the keyboard, so the person turns a schedule on only in Settings › Schedules.
//!
//! - A pause works for every granted client, a session's own processes included: it only turns a schedule off
//!   (`wb_schedule_pause`), whatever the state of its project.
//! - Run now runs only a schedule that is on, and acts as the person ([`person_acts`]).
//! - A session's own process deletes only a schedule an agent added ([`refuse_session_delete`]). A schedule the person
//!   added needs the person: Settings, or `nexus schedules delete` in their own terminal.

use nexus_remote::engine::Engine;
use nexus_workbench::event::Project;
use nexus_workbench::schedules::ScheduleView;
use serde_json::{Map, Value, json};

use super::grants::Scope;

pub const LIST: &str = "list_schedules";
pub const RUN: &str = "run_schedule";
pub const PAUSE: &str = "pause_schedule";
pub const DELETE: &str = "delete_schedule";

/// The key [`super::Outside`] sets on a delete's arguments (`delete_schedule`, `do_app_action`): true when a process
/// that one of the app's sessions started made the call. A client's own value is replaced.
pub const FROM_SESSION_ARG: &str = "_from_session";

/// What a session's process reads when it may not delete a schedule.
pub const PERSON_ADDED: &str = "The person added this schedule, so only the person deletes it: in Settings › Schedules, \
                                or with nexus schedules delete in their own terminal. You may pause it.";

/// Whether `name` is a schedules tool that changes something, and so needs a grant that may act.
pub fn acts(name: &str) -> bool {
    matches!(name, RUN | PAUSE | DELETE)
}

/// Whether `name` acts as the person: a process that one of the app's sessions started may not call it.
pub fn person_acts(name: &str) -> bool {
    name == RUN
}

/// Runs a schedules tool on the store owner. None: `name` is not one.
pub async fn run(engine: &Engine, name: &str, args: &Map<String, Value>) -> Option<Result<Value, String>> {
    Some(match name {
        LIST => list(engine, args).await,
        RUN => run_now(engine, args).await,
        PAUSE => pause(engine, args).await,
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

/// Run now: a run outside its times, counted against the day's cap. Only for a schedule that is on: one that is off
/// waits for the person, who runs or turns it on in Settings.
async fn run_now(engine: &Engine, args: &Map<String, Value>) -> Result<Value, String> {
    let id = id_arg(args)?;
    if !find(engine, &id).await?.schedule.enabled {
        return Err(format!(
            "{id} is off, so it does not run from outside Nexus. The person runs or turns it on in Settings › Schedules."
        ));
    }
    let thread = engine.schedule_run(&id).await?;
    Ok(json!({"scheduleId": id, "session": {"id": thread.id, "title": thread.title}}))
}

/// Turns the schedule off (`wb_schedule_pause`): only `enabled` changes, so it works whatever its project's state.
async fn pause(engine: &Engine, args: &Map<String, Value>) -> Result<Value, String> {
    let id = id_arg(args)?;
    let was_on = find(engine, &id).await?.schedule.enabled;
    let paused = engine.schedule_pause(id).await?;
    Ok(json!({"schedule": paused, "changed": was_on}))
}

/// Refuses a delete of schedule `id` from a session's process when the person added it ([`PERSON_ADDED`]). The call's
/// [`FROM_SESSION_ARG`] says where it came from.
pub async fn refuse_session_delete(engine: &Engine, id: &str, args: &Map<String, Value>) -> Result<(), String> {
    if args.get(FROM_SESSION_ARG) != Some(&Value::Bool(true)) {
        return Ok(());
    }
    if find(engine, id).await?.schedule.created_by.is_none() {
        return Err(PERSON_ADDED.into());
    }
    Ok(())
}

async fn delete(engine: &Engine, args: &Map<String, Value>) -> Result<Value, String> {
    let id = id_arg(args)?;
    refuse_session_delete(engine, &id, args).await?;
    engine.schedule_delete(id.clone()).await?;
    Ok(json!({"deleted": id}))
}

/// The schedules tools a grant of `scope` may call. None turns a schedule on.
pub fn definitions(scope: Scope) -> Vec<Value> {
    let id = json!({"schedule_id": {"type": "string", "description": "A schedule's id (s_…), from list_schedules."}});
    let by_id = json!({"type": "object", "properties": id, "required": ["schedule_id"], "additionalProperties": false});
    let mut tools = vec![json!({
        "name": LIST,
        "title": "List scheduled sessions",
        "description": "Lists the scheduled sessions of Nexus for desktop, every project's: each one's id, title, \
                        prompt, project, agent, model, permissionMode, when, enabled, nextRunAt (epoch ms), \
                        maxRunsPerDay, runsOnDay, createdBy (the session whose agent added it) and runs (newest first: \
                        at, trigger, status, threadId, note). timeZone names the zone the times are local to. Only the \
                        person turns a schedule on, in Settings › Schedules. Not Gateway routines.",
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
                "description": "Starts a session from a schedule that is on, now. It counts against the schedule's \
                                daily cap, and is refused past it. A schedule that is off is refused. Not from a \
                                session's own process.",
                "inputSchema": by_id.clone(),
                "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false}
            }),
            json!({
                "name": PAUSE,
                "title": "Pause a schedule",
                "description": "Turns a schedule off: it starts no session at its times until the person turns it on \
                                again in Settings. Anything else stays. It works even when its project is closed.",
                "inputSchema": by_id.clone(),
                "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
            }),
            json!({
                "name": DELETE,
                "title": "Delete a schedule",
                "description": "Deletes a schedule and its run history. The sessions it started stay. A session's own \
                                process deletes only a schedule an agent added.",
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
