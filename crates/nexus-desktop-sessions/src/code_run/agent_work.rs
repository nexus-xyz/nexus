//! The work of a session's agent, over the core protocol: its tasks, its context, its connection, the project's setup,
//! and the files and the folder it works on.
//!
//! None from a function here means that the engine did not do it, so the caller goes the older way
//! (`related_sessions.rs`).

use nexus_protocol::agent_work::{
    ChangeSessionWorktreeArgs, ChangeTaskArgs, CompactSessionArgs, ReadTaskOutputArgs, RestoreSessionFilesAnswer,
    RestoreSessionFilesArgs, TaskChange, WorktreeChange,
};
use nexus_protocol::args::{SessionArgs, SessionCommandArgs};
use nexus_protocol::ops::{
    ChangeSessionWorktree, ChangeTask, CompactSession, GetSessionConnection, Operation, ReadTaskOutput,
    RestoreSessionFiles, StopSessionSetup,
};
use nexus_protocol::wire::Seq;
use nexus_protocol_client::{CallError, Client};
use serde::Serialize;
use serde_json::{Value, json};

use super::local_commands::{Not, change};
use super::related_sessions::refused;
use super::session_logs::SessionLogs;

/// What the older call answers. None: the engine did not do it.
type Older<T = Value> = Option<Result<T, String>>;

fn value(answer: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(answer).map_err(|error| error.to_string())
}

impl SessionLogs {
    /// The older call `name` with its older answer. None: it is none of these, or the engine did not do it.
    pub(super) async fn work_call(&self, name: &str, args: &Value) -> Older {
        let id = args["threadId"].as_str()?;
        let text = |field: &str| args[field].as_str().map(str::to_owned);
        match name {
            "wb_task_stop" => {
                let stop = TaskChange::Stop { task: text("taskId")? };
                Some(self.change_task(id, stop).await?.map(|_| Value::Null))
            }
            "wb_task_background" => {
                let tool_call = text("toolUseId")?;
                let moved = self.change_task(id, TaskChange::Background { tool_call }).await?;
                Some(moved.map(|moved| json!({ "backgrounded": moved })))
            }
            "wb_task_output" => {
                let args = ReadTaskOutputArgs {
                    session: id.into(),
                    task: text("taskId")?,
                };
                Some(self.ask_agent::<ReadTaskOutput>(&args).await?.and_then(value))
            }
            "wb_connection" => {
                let args = SessionArgs { session: id.into() };
                let answer = self.ask_agent::<GetSessionConnection>(&args).await?;
                Some(answer.and_then(|answer| value(answer.connection)))
            }
            "wb_compact" => {
                let args = CompactSessionArgs {
                    session: id.into(),
                    instructions: text("instructions"),
                    idempotency_key: Client::new_key(),
                };
                Some(self.in_turn::<CompactSession>(id, &args).await?.map(|_| Value::Null))
            }
            "wb_setup_stop" => {
                let args = SessionCommandArgs {
                    session: id.into(),
                    idempotency_key: Client::new_key(),
                };
                Some(self.act::<StopSessionSetup>(&args).await?.map(|_| Value::Null))
            }
            "wb_move_to_worktree" => Some(
                self.change_worktree(id, WorktreeChange::Move)
                    .await?
                    .map(|()| Value::Null),
            ),
            _ => None,
        }
    }

    /// What changes when the files of session `id` go back to the end of the turn at event `turn`. Without `dry_run` they
    /// go back.
    pub(super) async fn restore_files(&self, id: &str, turn: i64, dry_run: bool) -> Older<RestoreSessionFilesAnswer> {
        let args = RestoreSessionFilesArgs {
            session: id.into(),
            after: Seq(u64::try_from(turn).ok()?),
            dry_run,
            idempotency_key: Client::new_key(),
        };
        self.in_turn::<RestoreSessionFiles>(id, &args).await
    }

    pub(super) async fn remove_worktree(&self, id: &str) -> Older<()> {
        self.change_worktree(id, WorktreeChange::Remove).await
    }

    async fn change_worktree(&self, id: &str, change: WorktreeChange) -> Older<()> {
        let args = ChangeSessionWorktreeArgs {
            session: id.into(),
            change,
            idempotency_key: Client::new_key(),
        };
        Some(self.in_turn::<ChangeSessionWorktree>(id, &args).await?.map(|_| ()))
    }

    /// Whether the agent moved the task to the background, for that change.
    async fn change_task(&self, id: &str, change: TaskChange) -> Older<bool> {
        let args = ChangeTaskArgs {
            session: id.into(),
            change,
            idempotency_key: Client::new_key(),
        };
        let changed = self.act::<ChangeTask>(&args).await?;
        Some(changed.map(|answer| answer.backgrounded == Some(true)))
    }

    /// A command that runs in the order of its session.
    async fn in_turn<O: Operation>(&self, id: &str, args: &O::Args) -> Older<O::Answer> {
        // A message can start an agent, and this must not wait for that.
        if self.is_sending(id) {
            return None;
        }
        self.act::<O>(args).await
    }

    async fn act<O: Operation>(&self, args: &O::Args) -> Older<O::Answer> {
        match change::<O>(&self.client()?, args, || true).await {
            Ok(answer) => Some(Ok(answer)),
            Err(not) => refused(not),
        }
    }

    /// A read that the agent's process answers. Any other way than its answer: the older read.
    async fn ask_agent<O: Operation>(&self, args: &O::Args) -> Older<O::Answer> {
        match self.client()?.call::<O>(args).await {
            Ok(answer) => Some(Ok(answer)),
            Err(CallError::Refused(error)) => refused(Not::Done(Some(error))),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
#[path = "agent_work_tests.rs"]
mod tests;
