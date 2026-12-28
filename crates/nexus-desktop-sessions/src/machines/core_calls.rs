//! What the person does in an open cloud session, over the core protocol: a message, Stop, the answer to a prompt and how
//! the agent works.
//!
//! Gateway takes them while the machine sleeps, and it goes on when this app closes. Only a session whose log comes
//! over the protocol (`core_log.rs`) goes this way: the server has it, and shows what the act did. Whatever the server
//! does not take goes to the machine over the relay, as before, and the relay's answer says why. Only a message that
//! waits on Gateway cannot (`core_queue.rs`): the machine does not have it.

use std::collections::BTreeMap;

use futures::FutureExt as _;
use futures::future::BoxFuture;
use nexus_protocol::args::{
    AnswerSessionPromptArgs, ConfigureSessionArgs, QueueChange, RewindSessionArgs, SendSessionMessageArgs,
    SessionCommandArgs,
};
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{
    AnswerSessionPrompt, ConfigureSession, InterruptSession, Operation, RewindSession, SendSessionMessage,
};
use nexus_protocol::turns::Decision;
use nexus_protocol::wire::Seq;
use nexus_protocol_client::{CallError, Client, Status};
use nexus_remote::machine::Status as MachineStatus;
use nexus_workbench::api::UpdateArgs;
use serde::Deserialize as _;
use serde_json::Value;

use super::Machines;
use super::core_queue::change_queued;

/// How many times a call goes out when the server does not answer. Each has the same key, so it counts once.
const TRIES: usize = 3;

/// The server has not answered, so nobody knows whether it did it.
#[derive(Debug)]
pub(crate) struct Unheard;

/// Whether the server did it. False: it has not, so the relay can.
type Done = Result<bool, Unheard>;

/// What the server answered, or why it did not do it, in its words when it has some.
pub(super) type Did<T = ()> = Result<Result<T, Option<String>>, Unheard>;

pub(super) async fn ask<O: Operation>(client: Client, args: O::Args) -> Did<O::Answer> {
    for _ in 0..TRIES {
        match client.call::<O>(&args).await {
            Ok(answer) => return Ok(Ok(answer)),
            Err(CallError::Lost | CallError::TimedOut) => {}
            Err(CallError::Refused(error)) => return Ok(Err(Some(error.message))),
            Err(_) => return Ok(Err(None)),
        }
    }
    Err(Unheard)
}

pub(super) async fn change<O: Operation>(client: Client, args: O::Args) -> Did {
    Ok(ask::<O>(client, args).await?.map(drop))
}

impl Machines {
    /// The connection and Gateway's id of session `thread` on cloud machine `machine`, while its log comes from there.
    pub(super) fn over_core(&self, machine: &str, thread: &str) -> Option<(Client, String)> {
        let live = |server: &mut super::Server| server.followed.get(thread).is_some_and(|one| one.streams_over_core());
        self.with_server(machine, live).filter(|live| *live)?;
        self.on_server(machine, thread)
    }

    /// The connection and Gateway's id of session `thread` on cloud machine `machine`, open in a window or not.
    pub(super) fn on_server(&self, machine: &str, thread: &str) -> Option<(Client, String)> {
        let session = self.with_server(machine, |server| {
            // The machine's other sessions have no name on Gateway.
            let cloud = server.setting.cloud.as_ref()?;
            cloud
                .session_id
                .clone()
                .filter(|_| cloud.thread_id.as_deref() == Some(thread))
        })??;
        let client = (self.core.lock().ok()?.clone()?)()?;
        (client.status() == Status::Up).then_some((client, session))
    }

    /// Sends message `id` with only words. `queued`: it waits for the turn that runs, else it joins that turn.
    pub(crate) async fn send_over_core(&self, machine: &str, thread: &str, id: &str, text: &str, queued: bool) -> Done {
        let busy = self.thread(machine, thread).is_some_and(|thread| thread.status.busy());
        // While a turn runs, the message can wait on the server. One that does not say what waits would hide it.
        let shows = |server: &mut super::Server| server.followed.get(thread).is_some_and(|one| one.queue.is_told());
        let shows = self.with_server(machine, shows) == Some(true);
        let Some((client, session)) = self.over_core(machine, thread).filter(|_| shows || !busy) else {
            return Ok(false);
        };
        let args = SendSessionMessageArgs {
            session: session.clone(),
            text: text.into(),
            attachments: Vec::new(),
            turn: None,
            team: None,
            web_search: None,
            delivery: None,
            idempotency_key: id.into(),
        };
        let Ok(sent) = ask::<SendSessionMessage>(client.clone(), args).await? else {
            return Ok(false);
        };
        if sent.queued && !queued && (busy || sent.position == Some(1)) {
            // Refused: its own turn began already. No answer: it waits, where the person sees it.
            let _ = change_queued(client, session, sent.turn, QueueChange::SendNow).await;
        }
        if let Some(cloud) = self.cloud_machines()
            && !matches!(cloud.status(machine), MachineStatus::Connected { .. })
        {
            // Gateway wakes the machine for it. This says so on the screen now, and connects once it is up.
            let _ = cloud.wake(machine);
        }
        Ok(true)
    }

    /// `call` with `args` over the protocol, when it is one that goes there.
    pub(super) fn call_over_core(&self, machine: &str, call: &str, args: &Value) -> Option<BoxFuture<'static, bool>> {
        let text = |name: &str| args.get(name).and_then(Value::as_str);
        let is_none = |name: &str| args.get(name).is_none_or(Value::is_null);
        let decision = match call {
            "wb_thread_update" => return self.configure(machine, args).or_else(|| self.place(machine, args)),
            "wb_rewind_message" => return self.rewind(machine, args),
            "wb_interrupt" => None,
            // The protocol has no word for a rule to add.
            "wb_approve" if is_none("suggestion") => Some(match text("decision")? {
                "allow" => Decision::Allow,
                "allowSession" => Decision::AllowSession,
                "deny" => Decision::Deny,
                _ => return None,
            }),
            _ => return None,
        };
        let (client, session) = self.over_core(machine, text("threadId")?)?;
        let answers = match args.get("answers").filter(|answers| !answers.is_null()) {
            // A server from before `answers` drops them without a word, and the agent would read none. The two came
            // together, so the feature stands for both.
            Some(_) if !client.hello()?.features.contains(&Feature::FullWorkspace) => return None,
            Some(answers) => Some(listed(answers)?),
            None => None,
        };
        let idempotency_key = Client::new_key();
        let done = match decision {
            None => {
                let args = SessionCommandArgs {
                    session,
                    idempotency_key,
                };
                change::<InterruptSession>(client, args).boxed()
            }
            Some(decision) => {
                let args = AnswerSessionPromptArgs {
                    session,
                    request_id: text("requestId")?.into(),
                    decision,
                    message: text("message").map(str::to_owned),
                    answers,
                    idempotency_key,
                };
                change::<AnswerSessionPrompt>(client, args).boxed()
            }
        };
        // All of these can be done twice, so an answer that was lost goes to the machine too.
        Some(done.map(|done| matches!(done, Ok(Ok(())))).boxed())
    }

    /// Back to before the person's message `seq`. The files stay as they are.
    fn rewind(&self, machine: &str, args: &Value) -> Option<BoxFuture<'static, bool>> {
        let to = args.get("seq").and_then(Value::as_u64)?;
        let (client, session) = self.over_core(machine, args.get("threadId")?.as_str()?)?;
        let args = RewindSessionArgs {
            session,
            to: Seq(to),
            idempotency_key: Client::new_key(),
        };
        let done = change::<RewindSession>(client, args);
        Some(done.map(|done| matches!(done, Ok(Ok(())))).boxed())
    }

    /// Another model, effort or mode, or fast mode. The server keeps it for a machine that sleeps, which takes it before
    /// the next message. None: `args` change something else.
    fn configure(&self, machine: &str, args: &Value) -> Option<BoxFuture<'static, bool>> {
        let UpdateArgs {
            thread_id,
            model,
            permission_mode,
            effort,
            fast,
            title: None,
            archived: None,
            orchestration: None,
            pinned: None,
            continue_at_reset: None,
            snoozed_until: None,
            keep_listed: None,
            settled: None,
            name: None,
            account: None,
        } = UpdateArgs::deserialize(args).ok()?
        else {
            return None;
        };
        let (client, session) = self.over_core(machine, &thread_id)?;
        let args = ConfigureSessionArgs {
            session,
            model,
            effort,
            mode: permission_mode,
            fast,
            idempotency_key: Client::new_key(),
            ..ConfigureSessionArgs::default()
        };
        let (machines, machine) = (self.me.clone(), machine.to_owned());
        let done = async move {
            let done = matches!(change::<ConfigureSession>(client, args.clone()).await, Ok(Ok(())));
            if done && let Some(machines) = machines.upgrade() {
                machines.configured(&machine, &thread_id, args);
            }
            done
        };
        Some(done.boxed())
    }

    /// Shows the settings `set` of a session whose machine is away. One that is connected tells them itself.
    fn configured(&self, machine: &str, thread: &str, set: ConfigureSessionArgs) {
        if self.connected_as(machine).is_some() {
            return;
        }
        let known = |value: String| Some(value).filter(|value| !value.is_empty());
        self.with_server(machine, |server| {
            let Some(held) = server.threads.get_mut(thread) else {
                return;
            };
            if let Some(model) = set.model {
                held.model = known(model);
            }
            if let Some(effort) = set.effort {
                held.effort = known(effort).and_then(|effort| serde_json::from_value(effort.into()).ok());
            }
            if let Some(mode) = set.mode.and_then(|mode| serde_json::from_value(mode.into()).ok()) {
                held.permission_mode = mode;
            }
            if let Some(fast) = set.fast {
                held.fast = fast;
            }
        });
        self.changed(machine);
    }
}

/// The answers to an agent's questions as the protocol has them: a list for each, also where the agent reads one text.
fn listed(answers: &Value) -> Option<BTreeMap<String, Vec<String>>> {
    let entries = |answer: &Value| match answer {
        Value::String(text) => Some(vec![text.clone()]),
        Value::Array(entries) => entries.iter().map(|entry| entry.as_str().map(str::to_owned)).collect(),
        _ => None,
    };
    let answers = answers.as_object()?.iter();
    answers
        .map(|(name, answer)| Some((name.clone(), entries(answer)?)))
        .collect()
}

#[cfg(test)]
#[path = "core_calls_tests.rs"]
pub(super) mod tests;
