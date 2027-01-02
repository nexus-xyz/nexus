//! The core protocol's `resolveSessionStart` and `createSession` on this computer. Both resolve the intent by the same
//! rules, so a session starts as its preview said.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::start::{
    CreateSessionArgs, ResolveSessionStartAnswer, SessionStart, StartIntent, StartSource, StartText,
};

use super::gather::{Ask, PersonPicks};
use super::{refused, resolve, text};
use crate::accounts::NamedAccount;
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
        self.resolved(intent, &self.workbench().start_authority(), Ask::ALL, false)
            .await
    }

    /// The start of `intent` for `account`, by what `ask` reads from Gateway. `bound`: a session is on the plan account
    /// that it names already, so that account is not asked to take a new one.
    pub(super) async fn resolved(
        &self,
        intent: &StartIntent,
        account: &StartAuthority,
        ask: Ask,
        bound: bool,
    ) -> std::result::Result<ResolveSessionStartAnswer, NotStarted> {
        if let Some(project) = &intent.project {
            let found = self.workbench().project(project);
            found.map_err(|reason| refused("project", reason))?;
        }
        let person = PersonPicks {
            cloud: Some(false),
            ..PersonPicks::default()
        };
        let mut facts = self.start_facts(intent, person, ask).await?;
        if bound {
            facts.bind(intent);
        }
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
            // For a cloud session. A session here reads the notes itself.
            notes: _,
        } = args;
        // Whoever is signed in from here on is who the session is for: the start is checked against it to its end.
        let account = self.workbench().start_authority();
        if asked_for.is_some_and(|asked| asked != account.account()) {
            return Err(refused("account", "The account changed before the session could start.").into());
        }
        if intent.text.trim().is_empty() && intent.attachments.is_empty() {
            return Err(Refusal::Argument("text", "The message is empty.".into()).into());
        }
        let request = request_id(&account.scope, &idempotency_key);
        let session = crate::creation_thread_id(&request)?;
        let named = intent.plan_account.clone();
        let named = named.map(|id| NamedAccount(Some(id).filter(|id| !id.is_empty())));
        let bound = self.workbench().has_thread(&session);
        if bound {
            self.check_named(&session, named.as_ref())?;
        } else {
            // Before the attachments are saved for it.
            crate::new_session::check(self.workbench())?;
        }
        let ask = Ask::to_start(&intent);
        let ResolveSessionStartAnswer { mut start, .. } = self.resolved(&intent, &account, ask, bound).await?;
        let agent = start.agent.value.as_deref().and_then(SessionAgent::parse);
        let agent = agent.ok_or_else(|| "The start names no agent.".to_owned())?;
        let (via, provider) = payer(start.provider.value.as_deref(), agent);
        let review = start.review.value.as_deref();
        let review = review.and_then(|url| pull_number(url, repo_of_pull(url).as_deref()));

        let project = match intent.project {
            Some(project) => project,
            None => self.no_project().await?.id,
        };
        // Marked before the session exists, so it never binds to sync or memory. Unmarked if it does not start.
        let mut incognito = None;
        if intent.incognito == Some(true) && !bound {
            let own_login = via == Via::Subscription && provider.is_none();
            crate::incognito::admits(agent, own_login)?;
            incognito = Some(crate::incognito::Begun::new(self.workbench(), &session)?);
        }
        // A retry finds the session its key made, which took the uploads already: an incognito one moved them.
        let (images, files) = if bound {
            (Vec::new(), Vec::new())
        } else {
            self.take_uploads(&session, &intent.attachments)?;
            self.attached(&session, &intent.attachments)?
        };
        let made = self
            .thread_create_on_account(
                CreateArgs {
                    request_id: Some(request),
                    project_id: project,
                    agent: agent.as_str().into(),
                    model: start.model.value.clone(),
                    permission_mode: start.mode.value.clone().unwrap_or_default(),
                    effort: start.effort.value.clone(),
                    fast: None,
                    owner: None,
                    message_id: None,
                    turn_token: None,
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
                &account,
                named.as_ref(),
            )
            .await?;
        if let Some(begun) = incognito {
            begun.keep();
        }
        self.check_named(&made.id, named.as_ref())?;
        start.plan_account = Some(self.bound_account(&made.id, start.plan_account)?);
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

    /// Refuses a start whose key made a session on another plan account than it names now.
    fn check_named(&self, session: &str, named: Option<&NamedAccount>) -> std::result::Result<(), NotStarted> {
        let account = self.workbench().record(session)?.summary.account;
        let pinned = self.workbench().reader().account_is_pinned(session)?;
        match pinned.then_some(NamedAccount(account)).as_ref() == named {
            true => Ok(()),
            false => {
                let why = "This start already made a session, and that one is not on this account.";
                Err(refused("planAccount", why).into())
            }
        }
    }

    /// The plan account that `session` is on. One that no start named is only sure once the agent runs, or when the
    /// agent has no other: until then a limit can still move it.
    fn bound_account(&self, session: &str, resolved: Option<StartText>) -> std::result::Result<StartText, NotStarted> {
        let wb = self.workbench();
        let summary = wb.record(session)?.summary;
        let from = resolved.map_or(StartSource::Default, |account| account.from);
        if summary.via != Via::Subscription || summary.provider.is_some() {
            return Ok(text(None::<&str>, StartSource::Default));
        }
        let sure = from == StartSource::Asked
            || wb.reader().has_spawned_agent(session)?
            || (summary.account.is_none() && wb.accounts(summary.agent).is_empty());
        let account = sure.then(|| summary.account.unwrap_or_default());
        Ok(text(account, from))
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
