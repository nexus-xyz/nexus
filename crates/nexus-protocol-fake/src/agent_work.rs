//! The `agentWork` operations. The fake's agent has no tasks, and no setup script.

use nexus_protocol::agent_work::{
    ChangeSessionWorktreeArgs, ChangeTaskArgs, CompactSessionArgs, ReadTaskOutputArgs, RestoreSessionFilesArgs,
    TaskChange, WorktreeChange,
};
use nexus_protocol::args::{SessionArgs, SessionCommandArgs};
use nexus_protocol::error::ErrorObject;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, Effect, parse};
use crate::engine::Session;

fn refused(message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message)
}

/// Refuses for a session whose agent does not run.
fn runs(session: &Session) -> Result<(), ErrorObject> {
    match session.row.get("state").and_then(Value::as_str) {
        Some("stopped") => Err(refused("The agent is not running.")),
        _ => Ok(()),
    }
}

/// Refuses while the agent works.
fn rests(session: &Session) -> Result<(), ErrorObject> {
    match session.running {
        Some(_) => Err(refused("Wait for the turn to end.")),
        None => Ok(()),
    }
}

impl FakeServer {
    pub(crate) fn change_task(&mut self, args: &Value) -> Answer {
        let args: ChangeTaskArgs = parse(args)?;
        let session = self.session(&args.session)?;
        match args.change {
            TaskChange::Stop { .. } => Ok(json!({})),
            TaskChange::Background { .. } => {
                runs(session)?;
                Ok(json!({"backgrounded": false}))
            }
        }
    }

    pub(crate) fn task_output(&self, args: &Value) -> Answer {
        let args: ReadTaskOutputArgs = parse(args)?;
        runs(self.session(&args.session)?)?;
        Err(refused("The agent has no such command."))
    }

    pub(crate) fn compact(&mut self, args: &Value) -> Answer {
        let args: CompactSessionArgs = parse(args)?;
        let session = self.session(&args.session)?;
        runs(session)?;
        rests(session)?;
        Ok(json!({}))
    }

    pub(crate) fn session_connection(&self, args: &Value) -> Answer {
        let args: SessionArgs = parse(args)?;
        let session = self.session(&args.session)?;
        runs(session)?;
        let model = &session.row["model"];
        Ok(json!({"connection": {"generation": "1", "reportedAt": 0, "model": model, "attribution": {}}}))
    }

    pub(crate) fn stop_setup(&mut self, args: &Value) -> Answer {
        let args: SessionCommandArgs = parse(args)?;
        self.session(&args.session)?;
        Ok(json!({}))
    }

    /// No turn of the fake changes a file, so none comes back.
    pub(crate) fn restore_files(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: RestoreSessionFilesArgs = parse(args)?;
        let session = self.session(&args.session)?;
        let ends = |event: &Value| event["seq"] == args.after.0 && event["event"]["kind"] == "turnEnd";
        if !session.events.iter().any(ends) {
            return Err(refused("That turn is not a finished turn of this session.").with_param("after"));
        }
        if !args.dry_run {
            rests(session)?;
            after.push(Effect::Store {
                session: args.session,
                event: json!({"kind": "revert", "turn": args.after, "files": 0}),
                turn: None,
            });
        }
        Ok(json!({"files": 0}))
    }

    pub(crate) fn change_worktree(&mut self, args: &Value) -> Answer {
        let args: ChangeSessionWorktreeArgs = parse(args)?;
        let session = self.session_mut(&args.session)?;
        let reason = match args.change {
            WorktreeChange::Move if session.workspace.has_own_branch() => {
                "This session already works in a worktree of its own.".to_owned()
            }
            WorktreeChange::Move => {
                session
                    .workspace
                    .move_to_own_branch(&format!("nexus/{}", args.session))?;
                return Ok(json!({"row": session.row()}));
            }
            WorktreeChange::Remove if session.workspace.has_own_branch() => {
                "The fake keeps a session's worktree.".to_owned()
            }
            WorktreeChange::Remove => "This session has no worktree to remove.".to_owned(),
            WorktreeChange::Other(change) => format!("This server does not know {change}."),
        };
        Err(refused(&reason).with_param("change"))
    }
}
