//! The core protocol's `resolveSessionStart` and `createSession` on this computer. Both resolve the intent by the same
//! rules, so a session starts as its preview said.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::start::{CreateSessionArgs, ResolveSessionStartAnswer, SessionStart, StartIntent};

use super::gather::{Ask, PersonPicks};
use super::{refused, resolve};
use crate::api::{Api, CreateArgs, StartAuthority, WorktreeArgs};
use crate::event::{SessionAgent, Via};
use crate::provider::InstanceId;
use crate::pull_link::{pull_number, repo_of_pull};
use crate::session_commands::Refusal;
use crate::turn_results::message_turn_id;

/// Why no session started.
#[derive(Debug)]
pub enum NotStarted {
    /// The intent asks for a value it may not have.
    Refused(ErrorObject),
    Failed(Refusal),
}

impl From<ErrorObject> for NotStarted {
    fn from(error: ErrorObject) -> Self {
        NotStarted::Refused(error)
    }
}

impl From<Refusal> for NotStarted {
    fn from(refusal: Refusal) -> Self {
        NotStarted::Failed(refusal)
    }
}

impl From<String> for NotStarted {
    fn from(reason: String) -> Self {
        NotStarted::Failed(reason.into())
    }
}

/// A session that [`Api::create_session`] started.
#[derive(Debug)]
pub struct Started {
    pub session: String,
    pub start: SessionStart,
    /// The first message's turn.
    pub turn: String,
}

/// The creation request that `key` names in ledger `scope`: a retry after a lost answer finds the same session.
pub fn request_id(scope: &str, key: &str) -> String {
    let name = format!("{scope}\n{key}");
    uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, name.as_bytes()).to_string()
}

/// How the engine's own start names who pays.
pub(super) fn payer(provider: Option<&str>, agent: SessionAgent) -> (Via, Option<InstanceId>) {
    let plan = agent.coding().map(InstanceId::subscription_own);
    match provider {
        None => (Via::Nexus, None),
        Some(id) if id == InstanceId::nexus().as_str() => (Via::Nexus, None),
        Some(id) if plan.is_some_and(|plan| plan.as_str() == id) => (Via::Subscription, None),
        Some(id) => (Via::Nexus, Some(InstanceId::new(id.to_owned()))),
    }
}

impl Api {
    /// `resolveSessionStart`. Gateway starts cloud sessions, so this computer offers no place but its own.
    pub async fn resolve_session_start(
        &self,
        intent: &StartIntent,
    ) -> std::result::Result<ResolveSessionStartAnswer, NotStarted> {
        self.resolved(intent, &self.workbench().start_authority(), Ask::ALL)
            .await
    }

    /// The start of `intent` for `account`, by what `ask` reads from Gateway.
    pub(super) async fn resolved(
        &self,
        intent: &StartIntent,
        account: &StartAuthority,
        ask: Ask,
    ) -> std::result::Result<ResolveSessionStartAnswer, NotStarted> {
        if let Some(project) = &intent.project {
            let found = self.workbench().project(project);
            found.map_err(|reason| refused("project", reason))?;
        }
        let person = PersonPicks {
            cloud: Some(false),
            ..PersonPicks::default()
        };
        let facts = self.start_facts(intent, person, ask).await?;
        Ok(ResolveSessionStartAnswer {
            account: Some(account.account()),
            ..resolve(intent, &facts)?
        })
    }

    /// `createSession`: starts the session that [`Api::resolve_session_start`] shows for the same intent.
    pub async fn create_session(&self, args: CreateSessionArgs) -> std::result::Result<Started, NotStarted> {
        let CreateSessionArgs {
            intent,
            account: asked_for,
            idempotency_key,
        } = args;
        // Whoever is signed in from here on is who the session is for: the start is checked against it to its end.
        let account = self.workbench().start_authority();
        if asked_for.is_some_and(|asked| asked != account.account()) {
            return Err(refused("account", "The account changed before the session could start.").into());
        }
        if intent.text.trim().is_empty() && intent.attachments.is_empty() {
            return Err(Refusal::Argument("text", "The message is empty.".into()).into());
        }
        let ResolveSessionStartAnswer { start, .. } = self.resolved(&intent, &account, Ask::to_start(&intent)).await?;
        let agent = start.agent.value.as_deref().and_then(SessionAgent::parse);
        let agent = agent.ok_or_else(|| "The start names no agent.".to_owned())?;
        let (via, provider) = payer(start.provider.value.as_deref(), agent);
        let review = start.review.value.as_deref();
        let review = review.and_then(|url| pull_number(url, repo_of_pull(url).as_deref()));

        let project = match intent.project {
            Some(project) => project,
            None => self.no_project().await?.id,
        };
        let request = request_id(&account.scope, &idempotency_key);
        let session = crate::creation_thread_id(&request)?;
        self.take_uploads(&session, &intent.attachments)?;
        let (images, files) = self.attached(&session, &intent.attachments)?;
        let made = self
            .thread_create_at_scope(
                CreateArgs {
                    request_id: Some(request),
                    project_id: project,
                    agent: agent.as_str().into(),
                    model: start.model.value.clone(),
                    permission_mode: start.mode.value.clone().unwrap_or_default(),
                    effort: start.effort.value.clone(),
                    fast: None,
                    via: via.as_str().into(),
                    provider,
                    text: intent.text,
                    images,
                    files,
                    worktree: start.worktree.value.then(|| WorktreeArgs {
                        branch: start.branch.value.clone(),
                        base: start.base.value.clone(),
                        review,
                        branch_prefix: intent.branch_prefix,
                    }),
                    orchestration: None,
                    name: None,
                },
                Some(&account),
            )
            .await?;
        let messages = self.workbench().reader().person_messages(&made.id)?;
        // The newest comes first, and a retry can find later ones.
        let first = *messages
            .last()
            .ok_or_else(|| "The message was not logged.".to_owned())?;
        Ok(Started {
            turn: message_turn_id(&made.id, first),
            session: made.id,
            start,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_names_one_request_in_each_organization() {
        assert_eq!(request_id("gw|org_1", "k-1"), request_id("gw|org_1", "k-1"));
        assert_ne!(request_id("gw|org_1", "k-1"), request_id("gw|org_2", "k-1"));
        assert!(crate::creation_thread_id(&request_id("gw|org_1", "k-1")).is_ok());
    }
}
