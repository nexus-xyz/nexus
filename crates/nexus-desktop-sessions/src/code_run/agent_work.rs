//! The work of a session's agent, over the core protocol: its tasks, its context, its connection, the project's setup,
//! and the files and the folder it works on.
//!
//! None from a function here means that the engine did not do it, so the caller goes the older way
//! (`related_sessions.rs`).

use nexus_protocol::agent_work::{
    ChangeSessionWorktreeArgs, ChangeTaskArgs, CompactSessionArgs, ReadTaskOutputArgs, RestoreSessionFilesArgs,
    TaskChange, WorktreeChange,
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

/// What a server answers to one of these calls.
type Done<T = Value> = Result<T, Not>;

fn value(answer: impl Serialize) -> Done {
    // These answers are plain records, so each has its JSON.
    Ok(serde_json::to_value(answer).unwrap_or_default())
}

/// Whether the older call `name` runs in the order of its session.
fn is_in_turn(name: &str) -> bool {
    matches!(name, "wb_compact" | "wb_move_to_worktree")
}

/// The older call `name` with its older answer, for `session` as `client`'s server names it. None: it is none of these.
pub(crate) async fn work(client: &Client, session: &str, name: &str, args: &Value) -> Option<Done> {
    let text = |field: &str| args[field].as_str().map(str::to_owned);
    let session = session.to_owned();
    let idempotency_key = Client::new_key();
    Some(match name {
        "wb_task_stop" => {
            let stop = TaskChange::Stop { task: text("taskId")? };
            change_task(client, session, stop).await.map(|_| Value::Null)
        }
        "wb_task_background" => {
            let tool_call = text("toolUseId")?;
            let moved = change_task(client, session, TaskChange::Background { tool_call }).await;
            moved.map(|moved| json!({ "backgrounded": moved }))
        }
        "wb_task_output" => {
            let task = text("taskId")?;
            let read = read::<ReadTaskOutput>(client, &ReadTaskOutputArgs { session, task }).await;
            read.and_then(value)
        }
        "wb_connection" => {
            let read = read::<GetSessionConnection>(client, &SessionArgs { session }).await;
            read.and_then(|answer| value(answer.connection))
        }
        "wb_compact" => {
            let args = CompactSessionArgs {
                session,
                instructions: text("instructions"),
                idempotency_key,
            };
            act::<CompactSession>(client, &args).await.map(|_| Value::Null)
        }
        "wb_setup_stop" => {
            let args = SessionCommandArgs {
                session,
                idempotency_key,
            };
            act::<StopSessionSetup>(client, &args).await.map(|_| Value::Null)
        }
        "wb_move_to_worktree" => {
            let args = ChangeSessionWorktreeArgs {
                session,
                change: WorktreeChange::Move,
                idempotency_key,
            };
            act::<ChangeSessionWorktree>(client, &args).await.map(|_| Value::Null)
        }
        _ => return None,
    })
}

async fn act<O: Operation>(client: &Client, args: &O::Args) -> Done<O::Answer> {
    change::<O>(client, args, || true).await
}

/// Whether the agent moved the task to the background, for that change.
async fn change_task(client: &Client, session: String, change: TaskChange) -> Done<bool> {
    let args = ChangeTaskArgs {
        session,
        change,
        idempotency_key: Client::new_key(),
    };
    let changed = act::<ChangeTask>(client, &args).await?;
    Ok(changed.backgrounded == Some(true))
}

/// A read that the agent's process answers. Any other way than its answer: the older read.
async fn read<O: Operation>(client: &Client, args: &O::Args) -> Done<O::Answer> {
    client.call::<O>(args).await.map_err(|error| match error {
        CallError::Refused(error) => Not::Done(Some(error)),
        _ => Not::Done(None),
    })
}

impl SessionLogs {
    /// The older call `name` with its older answer. None: it is none of these, or the engine did not do it.
    pub(super) async fn work_call(&self, name: &str, args: &Value) -> Older {
        let id = args["threadId"].as_str()?;
        // A message can start an agent, and this must not wait for that.
        if is_in_turn(name) && self.is_sending(id) {
            return None;
        }
        match work(&self.client()?, id, name, args).await? {
            Ok(answer) => Some(Ok(answer)),
            Err(not) => refused(not),
        }
    }

    /// How many files of session `id` changed since the turn that ended at event `turn`. Without `dry_run` they go back.
    pub(super) async fn restore_files(&self, id: &str, turn: i64, dry_run: bool) -> Older<u32> {
        let args = RestoreSessionFilesArgs {
            session: id.into(),
            after: Seq(u64::try_from(turn).ok()?),
            dry_run,
            idempotency_key: Client::new_key(),
        };
        let restored = self.in_turn::<RestoreSessionFiles>(id, &args).await?;
        Some(restored.map(|answer| answer.files))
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

    /// A command that runs in the order of its session.
    async fn in_turn<O: Operation>(&self, id: &str, args: &O::Args) -> Older<O::Answer> {
        // A message can start an agent, and this must not wait for that.
        if self.is_sending(id) {
            return None;
        }
        match act::<O>(&self.client()?, args).await {
            Ok(answer) => Some(Ok(answer)),
            Err(not) => refused(not),
        }
    }
}

#[cfg(test)]
#[path = "agent_work_tests.rs"]
mod tests;
