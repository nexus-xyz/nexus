//! Sessions that come from another session, over the core protocol: a fork, a side chat, a subsession, and their ends.
//!
//! None from a function here means that the engine did not do it, so the caller goes the older way
//! (`local_commands.rs`). A start that may have happened never goes twice: a second one makes a second session.

use std::path::Path;

use nexus_protocol::ops::{FinishSession, StartFromSession};
use nexus_protocol::related::{
    FinishSessionAnswer, FinishSessionArgs, RelatedStart, SessionFinish, StartFromSessionArgs,
};
use nexus_protocol::wire::Seq;
use nexus_protocol_client::Client;
use nexus_workbench::ForkSubscription;
use nexus_workbench::event::ThreadSummary;
use serde_json::{Value, json};

use super::local_commands::{Not, UNHEARD, change};
use super::session_logs::SessionLogs;

/// The engine's own refusal, in words for the person. None: it does not know the call or the session.
pub(super) fn refused<T>(not: Not) -> Option<Result<T, String>> {
    match not {
        Not::Done(Some(error)) if !matches!(error.code.as_str(), "unknown_call" | "session_not_found") => {
            Some(Err(error.message))
        }
        Not::Done(_) => None,
        Not::Heard => Some(Err(UNHEARD.into())),
    }
}

/// The session that just started, from the store in `data`.
pub(super) fn started(data: &Path, id: &str) -> Result<ThreadSummary, String> {
    crate::local_store::open_in(data)?
        .and_then(|store| store.thread(id).transpose())
        .map(|found| found.map(|record| record.summary))
        .unwrap_or_else(|| Err("Nexus started the session but cannot show it yet. Look in the sidebar.".into()))
}

impl SessionLogs {
    /// The older call `name` with its older answer. None: it is none of these, or the engine did not do it.
    /// `data`: the folder of this computer's sessions.
    pub(super) async fn related_call(&self, name: &str, args: &Value, data: &Path) -> Option<Result<Value, String>> {
        let id = args["threadId"].as_str()?;
        let how = match name {
            "wb_side_chat" => return self.start(id, RelatedStart::SideChat, data).await,
            "wb_subsession_start" => {
                let text = args["text"].as_str()?.into();
                return self.start(id, RelatedStart::Child { text }, data).await;
            }
            "wb_send_back" => SessionFinish::SendBack,
            "wb_subsession_merge" => SessionFinish::Merge,
            "wb_subsession_keep" => SessionFinish::Keep,
            "wb_subsession_discard" => SessionFinish::Discard,
            "wb_side_chat_close" => SessionFinish::Close,
            _ => return None,
        };
        Some(
            self.finish(id, how.clone())
                .await?
                .and_then(|answer| older(&how, answer)),
        )
    }

    async fn start(&self, id: &str, start: RelatedStart, data: &Path) -> Option<Result<Value, String>> {
        let session = self.start_from(id, start).await?.and_then(|new| started(data, &new));
        Some(session.and_then(|session| serde_json::to_value(session).map_err(|error| error.to_string())))
    }

    /// A fork of session `id` from turn `turn`, or from its latest: the new session's id.
    pub(super) async fn fork(
        &self,
        id: &str,
        turn: Option<i64>,
        subscription: Option<&ForkSubscription>,
    ) -> Option<Result<String, String>> {
        let after = turn.map(u64::try_from).transpose().ok()?.map(Seq);
        let start = RelatedStart::Fork {
            after,
            agent: subscription.map(|chosen| chosen.agent.as_str().into()),
            account: subscription.and_then(|chosen| chosen.account.clone()),
        };
        self.start_from(id, start).await
    }

    async fn start_from(&self, id: &str, start: RelatedStart) -> Option<Result<String, String>> {
        let client = self.client()?;
        let args = StartFromSessionArgs {
            session: id.into(),
            start,
            idempotency_key: Client::new_key(),
        };
        match change::<StartFromSession>(&client, &args, || true).await {
            Ok(answer) => Some(Ok(answer.row.id)),
            Err(not) => refused(not),
        }
    }

    async fn finish(&self, id: &str, how: SessionFinish) -> Option<Result<FinishSessionAnswer, String>> {
        // Commands of one session wait for each other. A message can start an agent, and this must not wait for that.
        if self.is_sending(id) {
            return None;
        }
        let client = self.client()?;
        let args = FinishSessionArgs {
            session: id.into(),
            how,
            idempotency_key: Client::new_key(),
        };
        match change::<FinishSession>(&client, &args, || true).await {
            Ok(answer) => Some(Ok(answer)),
            Err(not) => refused(not),
        }
    }
}

/// `answer` as the older call for `how` gives it.
fn older(how: &SessionFinish, answer: FinishSessionAnswer) -> Result<Value, String> {
    let merge = || match &answer.merge {
        Some(merge) => serde_json::to_value(merge).map_err(|error| error.to_string()),
        None => Err(UNHEARD.into()),
    };
    Ok(match how {
        SessionFinish::Merge => merge()?,
        SessionFinish::Keep => json!({"merge": merge()?, "discarded": answer.discarded}),
        SessionFinish::Discard => true.into(),
        SessionFinish::Close => answer.deleted.into(),
        SessionFinish::SendBack | SessionFinish::Other(_) => Value::Null,
    })
}

#[cfg(test)]
#[path = "related_sessions_tests.rs"]
mod tests;
