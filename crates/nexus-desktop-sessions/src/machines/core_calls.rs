//! What the person does in an open cloud session, over the core protocol: a message, Stop and the answer to a prompt.
//!
//! Gateway takes them while the machine sleeps, and it goes on when this app closes. Only a session whose log comes
//! over the protocol (`core_log.rs`) goes this way: the server has it, and shows what the act did. Whatever the server
//! does not take goes to the machine over the relay, as before, and the relay's answer says why.

use futures::FutureExt as _;
use futures::future::BoxFuture;
use nexus_protocol::args::{AnswerSessionPromptArgs, SendSessionMessageArgs, SessionCommandArgs};
use nexus_protocol::ops::{AnswerSessionPrompt, InterruptSession, Operation, SendSessionMessage};
use nexus_protocol::turns::Decision;
use nexus_protocol_client::{CallError, Client, Status};
use nexus_remote::machine::Status as MachineStatus;
use serde_json::Value;

use super::Machines;

/// How many times a call goes out when the server does not answer. Each has the same key, so it counts once.
const TRIES: usize = 3;

/// The server has not answered, so nobody knows whether it did it.
#[derive(Debug)]
pub(crate) struct Unheard;

/// Whether the server did it. False: it has not, so the relay can.
type Done = Result<bool, Unheard>;

async fn change<O: Operation>(client: Client, args: O::Args) -> Done {
    for _ in 0..TRIES {
        match client.call::<O>(&args).await {
            Ok(_) => return Ok(true),
            Err(CallError::Lost | CallError::TimedOut) => {}
            Err(_) => return Ok(false),
        }
    }
    Err(Unheard)
}

impl Machines {
    /// The connection and Gateway's id of session `thread` on cloud machine `machine`, while its log comes from there.
    pub(super) fn over_core(&self, machine: &str, thread: &str) -> Option<(Client, String)> {
        let session = self.with_server(machine, |server| {
            let live = server.followed.get(thread)?.streams_over_core();
            server.setting.cloud.as_ref()?.session_id.clone().filter(|_| live)
        })??;
        let client = (self.core.lock().ok()?.clone()?)()?;
        (client.status() == Status::Up).then_some((client, session))
    }

    /// Sends message `id` with only words. `queued`: it waits for the turn that runs. A message for that turn goes to
    /// the machine, which has it.
    pub(crate) async fn send_over_core(&self, machine: &str, thread: &str, id: &str, text: &str, queued: bool) -> Done {
        let busy = self.thread(machine, thread).is_some_and(|thread| thread.status.busy());
        let Some((client, session)) = self.over_core(machine, thread).filter(|_| queued || !busy) else {
            return Ok(false);
        };
        let args = SendSessionMessageArgs {
            session,
            text: text.into(),
            attachments: Vec::new(),
            turn: None,
            team: None,
            web_search: None,
            idempotency_key: id.into(),
        };
        let sent = change::<SendSessionMessage>(client, args).await?;
        if sent
            && let Some(cloud) = self.cloud_machines()
            && !matches!(cloud.status(machine), MachineStatus::Connected { .. })
        {
            // Gateway wakes the machine for it. This says so on the screen now, and connects once it is up.
            let _ = cloud.wake(machine);
        }
        Ok(sent)
    }

    /// `call` with `args` over the protocol, when it is one that goes there.
    pub(super) fn call_over_core(&self, machine: &str, call: &str, args: &Value) -> Option<BoxFuture<'static, bool>> {
        let text = |name: &str| args.get(name).and_then(Value::as_str);
        let is_none = |name: &str| args.get(name).is_none_or(Value::is_null);
        let decision = match call {
            "wb_interrupt" => None,
            // The protocol has no word for a rule to add. Answers to a question go to the machine: a server from before
            // `answers` would drop them.
            "wb_approve" if is_none("suggestion") && is_none("answers") => Some(match text("decision")? {
                "allow" => Decision::Allow,
                "allowSession" => Decision::AllowSession,
                "deny" => Decision::Deny,
                _ => return None,
            }),
            _ => return None,
        };
        let (client, session) = self.over_core(machine, text("threadId")?)?;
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
                    answers: None,
                    idempotency_key,
                };
                change::<AnswerSessionPrompt>(client, args).boxed()
            }
        };
        // Both can be done twice, so an answer that was lost goes to the machine too.
        Some(done.map(|done| done.unwrap_or(false)).boxed())
    }
}

#[cfg(test)]
#[path = "core_calls_tests.rs"]
mod tests;
