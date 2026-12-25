//! The sessions on agents of the person's own, through the calls that every session has. An app needs no other way to
//! read and steer one.
//!
//! Only an app that may ask for the agents themselves ([`super::custom_agents`]) sees them. For any other app they are
//! not there. A call that has no meaning for such a session is refused by [`Client::held`].

use std::collections::BTreeSet;
use std::sync::Arc;

use nexus_protocol::args::{
    AnswerSessionPromptArgs, DeleteSessionAnswer, DeleteSessionArgs, Empty, GetTurnArgs, ListSessionEventsArgs,
    RowAnswer, SendSessionMessageAnswer, SendSessionMessageArgs, SessionArgs, SessionCommandArgs, StopSessionArgs,
    UpdateSessionArgs, WatchSessionsArgs,
};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::rows::Place;
use nexus_protocol::turns::Decision;
use nexus_workbench::Workbench;
use nexus_workbench::local_acp::is_custom_thread_id;
use nexus_workbench::session_rows::OwnRows;
use nexus_workbench::store::custom::NAME_TAKEN;
use serde_json::Value;

use super::calls::{Answer, Client, args, failed, no_session, no_turn, ok, page_error, page_size, read};
use super::custom_agents::refused;
use crate::custom_agents::NO_PROCESS;
use crate::custom_agents::service::ServiceAgents;

/// The calls that such a session takes, beside `watchSession`.
const CALLS: &[&str] = &[
    ops::GetSession::INFO.name,
    ops::ListSessionEvents::INFO.name,
    ops::GetTurn::INFO.name,
    ops::SendSessionMessage::INFO.name,
    ops::InterruptSession::INFO.name,
    ops::StopSession::INFO.name,
    ops::AnswerSessionPrompt::INFO.name,
    ops::UpdateSession::INFO.name,
    ops::DeleteSession::INFO.name,
];

/// The sessions that one app may see. It reads off the async threads.
pub(super) struct OwnSessions(Option<Arc<ServiceAgents>>);

impl OwnSessions {
    /// The rows that `filter` shows of `ids`, or of every session. None before the host knows whose they are: a list
    /// never waits for Gateway, and gets them when they come.
    pub(super) fn rows(
        &self,
        workbench: &Workbench,
        ids: Option<&BTreeSet<String>>,
        filter: &WatchSessionsArgs,
        place: &Place,
    ) -> Answer<OwnRows> {
        if ids.is_some_and(|ids| !ids.iter().any(|id| is_custom_thread_id(id))) {
            return Ok(OwnRows::new());
        }
        let names = || self.0.as_ref().and_then(|agents| agents.names());
        let Some(known) = names() else {
            return Ok(OwnRows::new());
        };
        let rows = workbench.custom_acp_history().session_rows(ids, filter, place, &known);
        match rows {
            // The person signed out meanwhile.
            Err(_) if names().is_none() => Ok(OwnRows::new()),
            rows => rows.map_err(failed),
        }
    }
}

fn invalid(param: &str, reason: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", reason).with_param(param)
}

/// Refuses each argument of `given` that the call was sent with.
fn takes_no(given: &[(&str, bool)]) -> Answer<()> {
    match given.iter().find(|(_, given)| *given) {
        Some((param, _)) => Err(invalid(
            param,
            &format!("A session on an agent of the person's own takes no {param}."),
        )),
        None => Ok(()),
    }
}

/// What the agent's process or the store said when it did nothing.
fn did_nothing(reason: String) -> ErrorObject {
    ErrorObject::new("invalid_request", reason)
}

impl Client {
    pub(super) fn own_sessions(&self) -> OwnSessions {
        OwnSessions(self.custom_agents("").ok().cloned())
    }

    /// Whether session `id` is on an agent of the person's own. An error: it is, and this app cannot have it now.
    pub(super) async fn is_own_session(&self, id: &str) -> Answer<bool> {
        if !is_custom_thread_id(id) {
            return Ok(false);
        }
        let session = id.to_owned();
        let has = move |workbench: &Workbench| workbench.has_local_acp_thread(&session).map_err(failed);
        if !read(self.workbench(), has).await? {
            return Ok(false);
        }
        let agents = self.custom_agents("").map_err(|_| no_session(id))?;
        let ready = agents.runner(self.workbench()).await;
        ready.map_err(|refusal| refused(refusal, "session"))?;
        let session = id.to_owned();
        read(self.workbench(), move |workbench| {
            let thread = workbench.custom_acp_history().thread(&session);
            thread.map(|_| true).map_err(|_| no_session(&session))
        })
        .await
    }

    /// The answer to `call` when it names such a session and is one of [`CALLS`].
    pub(super) async fn on_own_session(&self, call: &Call) -> Option<Answer> {
        if !CALLS.contains(&call.call.as_str()) {
            return None;
        }
        let session = call.args.get("session").and_then(Value::as_str)?;
        match self.is_own_session(session).await {
            Ok(true) => Some(Box::pin(self.own_session(call.clone())).await),
            Ok(false) => None,
            Err(error) => Some(Err(error)),
        }
    }

    async fn own_session(&self, call: Call) -> Answer {
        let agents = self.custom_agents(&call.call)?;
        let runner = agents.runner(self.workbench()).await;
        let runner = runner.map_err(|refusal| refused(refusal, "session"))?;
        let done = Empty {};
        match call.call.as_str() {
            name if name == ops::GetSession::INFO.name => {
                let SessionArgs { session } = args::<ops::GetSession>(call.args)?;
                let (place, names) = (self.place.clone(), agents.names().unwrap_or_default());
                let now = read(self.workbench(), move |workbench| {
                    let now = workbench.custom_acp_history().session_now(&session, &place, &names);
                    now.map_err(failed)?.ok_or_else(|| no_session(&session))
                });
                ok::<ops::GetSession>(&now.await?)
            }
            name if name == ops::ListSessionEvents::INFO.name => {
                let ListSessionEventsArgs { session, after, limit } = args::<ops::ListSessionEvents>(call.args)?;
                let page = read(self.workbench(), move |workbench| {
                    let history = workbench.custom_acp_history();
                    let page = history.session_page(&session, after.0, page_size(limit));
                    page.map_err(page_error)
                });
                ok::<ops::ListSessionEvents>(&page.await?)
            }
            name if name == ops::GetTurn::INFO.name => {
                let args: GetTurnArgs = args::<ops::GetTurn>(call.args)?;
                let history = self.workbench().custom_acp_history();
                ok::<ops::GetTurn>(&history.turn(&args, &self.limits).await.map_err(no_turn)?)
            }
            name if name == ops::SendSessionMessage::INFO.name => {
                let args: SendSessionMessageArgs = args::<ops::SendSessionMessage>(call.args)?;
                takes_no(&[
                    ("attachments", !args.attachments.is_empty()),
                    ("turn", args.turn.is_some()),
                    ("team", args.team.is_some()),
                    ("webSearch", args.web_search.is_some()),
                ])?;
                if args.text.trim().is_empty() {
                    return Err(invalid("text", "Write a message first."));
                }
                let _sending = self.workbench().admit_local_acp().map_err(did_nothing)?;
                let sent = runner.send(args.session, args.text).await.map_err(did_nothing)?;
                ok::<ops::SendSessionMessage>(&SendSessionMessageAnswer {
                    turn: sent.turn,
                    queued: sent.position.is_some(),
                    position: sent.position.map(|at| u32::try_from(at).unwrap_or(u32::MAX)),
                })
            }
            name if name == ops::InterruptSession::INFO.name => {
                let SessionCommandArgs { session, .. } = args::<ops::InterruptSession>(call.args)?;
                match runner.interrupt(session).await {
                    // Nothing runs, as after an interrupt of any other session at rest.
                    Err(reason) if reason == NO_PROCESS => {}
                    stopped => stopped.map_err(did_nothing)?,
                }
                ok::<ops::InterruptSession>(&done)
            }
            name if name == ops::StopSession::INFO.name => {
                // Its next message starts it again, also without `restart`.
                let StopSessionArgs { session, .. } = args::<ops::StopSession>(call.args)?;
                runner.stop(session).await.map_err(did_nothing)?;
                ok::<ops::StopSession>(&done)
            }
            name if name == ops::AnswerSessionPrompt::INFO.name => {
                let args: AnswerSessionPromptArgs = args::<ops::AnswerSessionPrompt>(call.args)?;
                takes_no(&[("message", args.message.is_some()), ("answers", args.answers.is_some())])?;
                let allow = match args.decision {
                    Decision::Allow => true,
                    Decision::Deny => false,
                    _ => return Err(invalid("decision", "This prompt takes only allow or deny.")),
                };
                let decided = runner.decide(args.session, args.request_id, allow).await;
                decided.map_err(|reason| {
                    log::debug!("an answer to an agent of the person's own: {reason}");
                    ErrorObject::new("prompt_not_open", "The prompt is not open any more.").with_param("requestId")
                })?;
                ok::<ops::AnswerSessionPrompt>(&done)
            }
            name if name == ops::UpdateSession::INFO.name => {
                let args: UpdateSessionArgs = args::<ops::UpdateSession>(call.args)?;
                takes_no(&[
                    ("settled", args.settled.is_some()),
                    ("snoozedUntil", args.snoozed_until.is_some()),
                    ("continueAtReset", args.continue_at_reset.is_some()),
                ])?;
                let session = args.session.clone();
                let name = args.name.map(|name| Some(name).filter(|name| !name.is_empty()));
                let updated = runner.update_details(args.session, args.archived, args.pinned, name, args.title);
                updated.await.map_err(|reason| match reason.as_str() {
                    NAME_TAKEN => ErrorObject::new("name_taken", "Another session has this name.").with_param("name"),
                    _ => did_nothing(reason),
                })?;
                let (place, names) = (self.place.clone(), agents.names().unwrap_or_default());
                let row = read(self.workbench(), move |workbench| {
                    let now = workbench.custom_acp_history().session_now(&session, &place, &names);
                    let now = now.map_err(failed)?.ok_or_else(|| no_session(&session))?;
                    Ok(RowAnswer { row: now.row })
                });
                ok::<ops::UpdateSession>(&row.await?)
            }
            _ => {
                let DeleteSessionArgs { session, .. } = args::<ops::DeleteSession>(call.args)?;
                runner.delete(session).await.map_err(did_nothing)?;
                ok::<ops::DeleteSession>(&DeleteSessionAnswer::default())
            }
        }
    }
}
