//! The tools for the checks of a fan-out. Part 3 of #2010. An agent checks the attempts it started and reads their
//! verdicts.
//!
//! `verify_sessions` runs and stops checks. `verification_status` only reads: the state of each attempt, and the
//! project's commands by id and name. The split keeps the reads free of an approval, because an agent that waits for a
//! check reads it many times.
//!
//! The check is a command from the project's own list, picked by `script_id`. The call never carries a command, and
//! `commands` never shows one. The tools show no terminal output, do not merge and do not pick a winner. Each attempt
//! answers for itself: an error on one does not stop the others.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::Workbench;
use crate::linked::{OrchCode, OrchError};
use crate::verify::Outcome;
use crate::verify_run::REFUSED;

use super::tools::{bad, result};

pub const NAME: &str = "verify_sessions";
pub const STATUS: &str = "verification_status";
pub const NAMES: [&str; 2] = [NAME, STATUS];

const MAX_ATTEMPTS: usize = 16;
const FLAG: &str = "check works only while NEXUS_VERIFY_FAN_OUT is on.";

pub(super) fn definitions() -> [Value; 2] {
    [
        json!({
            "name": NAME,
            "title": "Check the attempts of a fan-out",
            "description": format!(
                "Runs the project's check on subsessions this session started. check queues the project command \
                 script_id on each attempt, one at a time. Read the ids with {STATUS} commands. stop ends a check \
                 that waits or runs. Read the verdicts with {STATUS}. At most {MAX_ATTEMPTS} attempts a call. {FLAG}"
            ),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["check", "stop"]},
                    "session_ids": {"type": "array", "items": {"type": "string", "minLength": 1}, "minItems": 1,
                        "maxItems": MAX_ATTEMPTS, "description": "The attempts, subsessions this session started."},
                    "script_id": {"type": "string", "minLength": 1, "description": "For check: a command's id."}
                },
                "required": ["action", "session_ids"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false}
        }),
        json!({
            "name": STATUS,
            "title": "Read the checks of a fan-out",
            "description": format!(
                "status gives, for each attempt, its state (checking, never_checked, passed, failed, could_not_run or \
                 stopped), tested_commit, head, and fresh: true when the last finished verdict is on the head, false \
                 when the branch moved after it. fresh describes that verdict, also while a new check runs. Trust a \
                 pass only when it is fresh. commands lists the project's commands by id and name, without the \
                 command text. It shows no command output. At most {MAX_ATTEMPTS} attempts a call."
            ),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["status", "commands"]},
                    "session_ids": {"type": "array", "items": {"type": "string", "minLength": 1}, "minItems": 1,
                        "maxItems": MAX_ATTEMPTS, "description": "For status: the attempts."}
                },
                "required": ["action"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
        }),
    ]
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Action {
    Check,
    Stop,
    Status,
    Commands,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    action: Action,
    #[serde(default)]
    session_ids: Option<Vec<String>>,
    #[serde(default)]
    script_id: Option<String>,
}

/// Whether `input` is a well-formed call to the tool that serves its action.
fn valid(input: &Input, status_tool: bool) -> bool {
    let ids = input
        .session_ids
        .as_deref()
        .is_some_and(|ids| (1..=MAX_ATTEMPTS).contains(&ids.len()) && ids.iter().all(|id| !id.is_empty()));
    match input.action {
        Action::Check => !status_tool && ids && input.script_id.as_deref().is_some_and(|id| !id.is_empty()),
        Action::Stop => !status_tool && ids && input.script_id.is_none(),
        Action::Status => status_tool && ids && input.script_id.is_none(),
        Action::Commands => status_tool && input.session_ids.is_none() && input.script_id.is_none(),
    }
}

fn parse(arguments: Option<&Value>, status_tool: bool) -> Result<Input, OrchError> {
    let input = arguments.and_then(|value| serde_json::from_value::<Input>(value.clone()).ok());
    input.filter(|input| valid(input, status_tool)).ok_or_else(|| {
        bad(if status_tool {
            "Give the action status with 1 to 16 session_ids, or the action commands with none."
        } else {
            "Give the action check or stop, 1 to 16 session_ids, and for check a script_id."
        })
    })
}

/// `verify_sessions` for session `caller`. `enabled` is the flag: only `check` needs it.
pub async fn call(workbench: &Workbench, caller: &str, arguments: Option<&Value>, enabled: bool) -> Value {
    let input = match parse(arguments, false) {
        Ok(input) => input,
        Err(error) => return result(Err(error)),
    };
    let parent = match workbench
        .orchestrating_parent(caller)
        .and_then(|parent| workbench.check_plan_mutation(&parent, "check attempts").map(|_| parent))
    {
        Ok(parent) => parent,
        Err(error) => return result(Err(error)),
    };
    let mut attempts = Vec::new();
    for id in input.session_ids.iter().flatten() {
        let done = match started(workbench, &parent.summary.id, id) {
            Err(error) => Err(error),
            Ok(()) => act(workbench, id, &input, enabled).await,
        };
        attempts.push(answer(id, done, workbench).await);
    }
    result(Ok(json!({"attempts": attempts})))
}

/// `verification_status` for session `caller`.
pub async fn status_call(workbench: &Workbench, caller: &str, arguments: Option<&Value>) -> Value {
    let input = match parse(arguments, true) {
        Ok(input) => input,
        Err(error) => return result(Err(error)),
    };
    let parent = match workbench.orchestrating_parent(caller) {
        Ok(parent) => parent,
        Err(error) => return result(Err(error)),
    };
    if input.action == Action::Commands {
        return result(commands(workbench, &parent.summary.project_id));
    }
    let mut attempts = Vec::new();
    for id in input.session_ids.iter().flatten() {
        let done = started(workbench, &parent.summary.id, id);
        attempts.push(answer(id, done, workbench).await);
    }
    result(Ok(json!({"attempts": attempts})))
}

/// The project's commands by id and name. The command text stays out of the answer.
fn commands(workbench: &Workbench, project: &str) -> Result<Value, OrchError> {
    let scripts = workbench
        .project_scripts(project)
        .map_err(|message| OrchError::new(OrchCode::Failed, message))?;
    let listed: Vec<Value> = scripts
        .iter()
        .map(|script| json!({"id": script.id, "name": script.name}))
        .collect();
    Ok(json!({"commands": listed}))
}

/// Only the session that started an attempt, in the organization Nexus is signed in to, may use these tools on it.
pub(super) fn started(workbench: &Workbench, parent: &str, id: &str) -> Result<(), OrchError> {
    let record = workbench
        .record(id)
        .ok()
        .filter(|record| record.summary.parent_thread_id.as_deref() == Some(parent));
    match record {
        None => Err(OrchError::new(
            OrchCode::NotYourSession,
            format!("{id} is not a session this one started."),
        )),
        Some(record) if !workbench.in_scope(&record.scope) => Err(OrchError::new(
            OrchCode::OrgMismatch,
            "That session is not in the organization Nexus is signed in to.",
        )),
        Some(_) => Ok(()),
    }
}

/// Does the action, once `started` allowed it.
async fn act(workbench: &Workbench, id: &str, input: &Input, enabled: bool) -> Result<(), OrchError> {
    let failed = |message: String| OrchError::new(OrchCode::Failed, message);
    match input.action {
        Action::Check if !enabled => Err(OrchError::new(OrchCode::Off, REFUSED)),
        Action::Check => {
            let script = input.script_id.as_deref().unwrap_or_default();
            workbench.run_check(id, script).await.map_err(failed)
        }
        Action::Stop => workbench.stop_check(id).await.map_err(failed),
        Action::Status | Action::Commands => Ok(()),
    }
}

/// One attempt's entry: its view after the action, or its error.
async fn answer(id: &str, done: Result<(), OrchError>, workbench: &Workbench) -> Value {
    let viewed = match done {
        Ok(()) => view(workbench, id).await,
        Err(error) => Err(error),
    };
    match viewed {
        Ok(mut view) => {
            view["session_id"] = json!(id);
            view
        }
        Err(error) => json!({"session_id": id, "error": error}),
    }
}

async fn view(workbench: &Workbench, id: &str) -> Result<Value, OrchError> {
    let seen = workbench
        .check_view(id)
        .await
        .map_err(|message| OrchError::new(OrchCode::Failed, message))?;
    let verdict = seen.attempt.as_ref().and_then(|attempt| attempt.verdict.as_ref());
    let state = match (seen.pending, verdict.map(|verdict| verdict.outcome)) {
        (true, _) => "checking",
        (false, None) => "never_checked",
        (false, Some(Outcome::Passed)) => "passed",
        (false, Some(Outcome::Failed)) => "failed",
        (false, Some(Outcome::CouldNotRun)) => "could_not_run",
        (false, Some(Outcome::Stopped)) => "stopped",
    };
    let tested = verdict.map(|verdict| &verdict.commit);
    let mut view = json!({
        "state": state,
        "tested_commit": tested,
        "head": seen.head,
        "fresh": tested.zip(seen.head.as_ref()).map(|(tested, head)| tested == head),
    });
    // The judge's pick, on the attempt it picked and only while every attempt is at the commit the judge read.
    if let Some(pick) = workbench.fresh_picks(&[id.to_string()]).await.remove(id) {
        view["recommended"] = json!({"reason": pick.reason, "judge": pick.judge});
    }
    Ok(view)
}
