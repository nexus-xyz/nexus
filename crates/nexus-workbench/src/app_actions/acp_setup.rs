//! Route portable ACP profiles to the Desktop review owner.

use std::sync::{Arc, OnceLock, Weak};

use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::setup_rights;
use crate::acp_profile::setup::{Proposal, validate};
use crate::acp_profile::{LocalScope, ProfileConflict};
use crate::event::{PermissionMode, SessionAgent};
use crate::orchestra::{AppActions, Grant};
use crate::store::ThreadRecord;
use crate::{Inner, Live, LiveState, TurnPhase, Workbench};

pub const LIST_PROFILES: &str = "acp.profiles.list";

mod revoke;
pub(super) use revoke::Revocation;
pub use revoke::{NOT_APPROVED, REVOKE_PROFILE, RevokeTarget};

pub(super) fn list_profiles(
    workbench: &crate::Workbench,
    _: &dyn super::Targets,
    args: &serde_json::Map<String, Value>,
) -> Result<super::Outcome, crate::linked::OrchError> {
    if !args.is_empty() {
        return Err(crate::linked::OrchError::new(
            crate::linked::OrchCode::BadInput,
            "This action takes no arguments.",
        ));
    }
    let result = workbench
        .inner
        .host
        .local_acp_profiles()
        .map_err(crate::linked::OrchError::from)?;
    Ok(super::Outcome {
        result,
        undo: Vec::new(),
    })
}

pub const HELP: &str = "acp.setup.help";
pub const PROPOSE: &str = "acp.setup.propose";
pub const STATUS: &str = "acp.setup.status";

pub(crate) const INSTRUCTIONS: &str = "To set up a custom ACP agent, use find_app_action. Open acp.setup.help for the profile format and Desktop review steps.";

#[cfg(not(windows))]
const EXAMPLE: &str =
    r#"{"version":1,"name":"Example agent","protocol":"acp","command":"/opt/example/bin/example-agent"}"#;
#[cfg(windows)]
const EXAMPLE: &str =
    r#"{"version":1,"name":"Example agent","protocol":"acp","command":"C:\\Example\\example-agent.exe"}"#;

/// The current Desktop review authority.
/// Rotate the epoch on sign-out and each sign-in change, even if the same account returns.
#[derive(Clone)]
pub struct Authority {
    pub scope: String,
    pub local_scope: LocalScope,
    pub epoch: Uuid,
    /// Copy the trusted authority held by the Desktop composer when it stamps direct input.
    pub composer_authority: Option<String>,
}

impl Authority {
    /// Match a review or status receipt by account and queue epoch.
    /// A composer authority change leaves admitted proposals with the same epoch.
    pub fn same_epoch(&self, current: &Self) -> bool {
        self.scope == current.scope && self.local_scope == current.local_scope && self.epoch == current.epoch
    }
}

/// The session and run that made a proposal under this Desktop authority.
#[derive(Clone)]
pub struct Owner {
    workbench: Weak<Inner>,
    session: String,
    run: String,
    choice_identity: Option<String>,
    authority: Authority,
}

impl Owner {
    pub fn session_id(&self) -> &str {
        &self.session
    }

    pub fn run_id(&self) -> &str {
        &self.run
    }

    pub fn authority(&self) -> &Authority {
        &self.authority
    }

    /// Check the run for review, status, or preparation.
    pub fn is_current(&self, current: &Authority) -> bool {
        self.eligible_live(current)
            .is_some_and(|live| self.holds_grant(&live.state()))
    }

    /// Accept the human decision while the original run's grant is current.
    ///
    /// Use nonblocking Desktop guards inside the closure. Recheck the exact ticket, review, surface
    /// and authority, then move the reserved review to saving in memory.
    /// Finish the prepared write and publish its outcome after this method releases the live lock.
    pub fn authorize_if_current<T>(&self, current: &Authority, accept: impl FnOnce() -> T) -> Option<T> {
        let live = self.eligible_live(current)?;
        let state = live.state();
        let decision = self.holds_grant(&state).then(accept);
        drop(state);
        decision
    }

    fn eligible_live(&self, current: &Authority) -> Option<Arc<Live>> {
        if !self.authority.same_epoch(current) {
            return None;
        }
        let wb = Workbench {
            inner: self.workbench.upgrade()?,
        };
        eligible_caller(&wb, &self.session, current, self.choice_identity.as_deref())
            .then(|| wb.live(&self.session))
            .flatten()
    }

    fn holds_grant(&self, state: &LiveState) -> bool {
        state.can_send_input()
            && state.grant.as_ref().is_some_and(|grant| {
                grant.toolsets.app == AppActions::Full
                    && grant.agent_id == self.run
                    && grant.choice_identity == self.choice_identity
            })
    }
}

/// One request from an active turn that may submit a draft. A copy gives no more: each admission checks the turn again.
#[derive(Clone)]
pub struct Submission {
    owner: Owner,
    origin: setup_rights::Origin,
    received_turn: String,
}

impl Submission {
    /// Recheck the exact active turn and grant before admitting a proposal.
    /// Revalidate the Desktop authority with nonblocking guards in the closure.
    /// Only update the in-memory review queue while the live turn is locked.
    pub fn admit(self, current: &Authority, enqueue: impl FnOnce(Owner) -> Outcome) -> Outcome {
        let Self {
            owner,
            origin,
            received_turn,
        } = self;
        if current.composer_authority.as_deref() != Some(origin.authority().as_str()) {
            return Outcome::Unavailable;
        }
        let Some(live) = owner.eligible_live(current) else {
            return Outcome::Unavailable;
        };
        let state = live.state();
        if !owner.holds_grant(&state)
            || !origin.matches(&state)
            || state.turns.front().is_none_or(|turn| turn.id != received_turn)
        {
            return Outcome::Unavailable;
        }
        enqueue(owner)
    }
}

/// Desktop's local, human-owned review queue.
pub trait Review: Send + Sync {
    /// Return the current authority only when policy and the review surface permit setup.
    /// This snapshot must be cheap and must not read credentials.
    fn authority(&self) -> Result<Authority, Unavailable>;

    fn revoke_target(
        &self,
        authority: &Authority,
        id: crate::acp_profile::ProfileId,
    ) -> Result<Option<RevokeTarget>, String>;

    fn revoke_profile(&self, wb: &Workbench, authority: &Authority, target: &RevokeTarget) -> Result<(), String>;

    /// Queue one draft per authority epoch through Submission::admit.
    /// The human decision path checks the owner again before saving.
    fn propose(&self, submission: Submission, proposal: Proposal) -> Outcome;

    /// Recheck the owner and report this origin's latest accepted submission.
    /// A rejected conflict leaves the previous receipt intact.
    /// Return Pending until the run records the outcome, or Unavailable for a missing receipt.
    fn status(&self, owner: Owner) -> Outcome;
}

/// The review that proposals go to, or why there is none.
pub type Found = Result<Arc<dyn Review>, Unavailable>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    Platform,
    FlagOff,
    ServiceMode,
    ManagedInstall,
    Session,
    PlanMode,
    Account,
    ReviewSurface,
    LocalStorage,
    DesktopOnly,
    NotReady,
}

impl Unavailable {
    fn response(self) -> Value {
        let message = match self {
            Self::Platform => "Custom agents are not available on this platform yet.",
            Self::FlagOff => {
                "Custom agents are off in this Desktop. On Linux, start Desktop with NEXUS_DESKTOP_LOCAL_ACP=1."
            }
            Self::ServiceMode => "Custom agents are off while Nexus keeps agents running in the background.",
            Self::ManagedInstall => "Custom agents are off in this organization-managed Desktop install.",
            Self::Session => "Ask in a top-level session in Desktop.",
            Self::PlanMode => "Leave plan mode to set up a custom agent.",
            Self::Account => "Sign in to Nexus in Desktop first.",
            Self::ReviewSurface => "Open the Nexus Desktop window and try again.",
            Self::LocalStorage => "Custom agent setup needs working local storage in Desktop.",
            Self::DesktopOnly => "Custom agent setup is available only in Nexus Desktop.",
            Self::NotReady => "Custom agent setup is unavailable in this run.",
        };
        json!({"status": "unavailable", "message": message})
    }
}

static SERVICE_BLOCKER: OnceLock<Unavailable> = OnceLock::new();

/// Set the setup blocker before the Desktop background service runs any sessions.
pub fn set_desktop_service_blocker(reason: Unavailable) {
    let _ = SERVICE_BLOCKER.set(reason);
}

pub fn no_desktop_review() -> Unavailable {
    SERVICE_BLOCKER.get().copied().unwrap_or(Unavailable::DesktopOnly)
}

#[derive(Clone, PartialEq, Eq)]
pub enum Outcome {
    Pending,
    Declined,
    Unavailable,
    Conflict,
    ProfileConflict(ProfileConflict),
    /// The person approved the profile and Desktop saved it.
    Applied,
}

impl Outcome {
    fn response(self) -> Value {
        let (status, message) = match self {
            Self::ProfileConflict(conflict) => return json!({"status": "conflict", "message": conflict.to_string()}),
            Self::Pending => (
                "pending",
                "A draft awaits human review in Desktop. Use acp.setup.status after review.",
            ),
            Self::Declined => ("declined", "The person declined the custom ACP profile."),
            Self::Unavailable => (
                "unavailable",
                "Custom ACP setup or its latest proposal is unavailable in this session. Ask the person to review it in Desktop.",
            ),
            Self::Conflict => (
                "conflict",
                "The proposal conflicts with another draft or a saved profile. Ask the person to review it in Desktop.",
            ),
            Self::Applied => (
                "applied",
                "Desktop saved the human-approved profile. Launch is a separate step for the person.",
            ),
        };
        json!({"status": status, "message": message})
    }
}

pub(crate) fn unavailable() -> Value {
    Outcome::Unavailable.response()
}

const ENV_GUIDANCE: &str =
    "Desktop cannot save environment values. Omit env and use an agent that needs no custom environment variables.";

fn invalid_proposal() -> Value {
    json!({"status": "invalid", "message": "Check acp.setup.help. Supply a version 1 ACP profile with a local command and literal arguments. Omit env."})
}

#[derive(Clone, Copy)]
pub enum Action {
    Help,
    Propose,
    Status,
    Revoke,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposalArgs<'a> {
    profile: &'a str,
}

impl Action {
    pub(crate) fn proposal_args() -> Value {
        json!({
            "type": "object", "required": ["profile"], "additionalProperties": false,
            "properties": {"profile": {
                "type": "string",
                "description": "One portable JSON profile as text. Use acp.setup.help for the format. Keep credentials out."
            }}
        })
    }

    pub(crate) fn run(
        self,
        wb: &Workbench,
        caller: &str,
        grant: Option<&Grant>,
        args: Option<&Value>,
        received_turn: Option<String>,
    ) -> Result<Value, crate::linked::OrchError> {
        let (review, owner) = match context(wb, caller, grant) {
            Ok(context) => context,
            Err(reason) if matches!(self, Self::Help) => return Ok(reason.response()),
            Err(_) => return Ok(unavailable()),
        };
        Ok(match self {
            Self::Revoke => return revoke::ask(wb, owner, review.as_ref(), args),
            Self::Help | Self::Status
                if args.is_some_and(|args| !args.as_object().is_some_and(|args| args.is_empty())) =>
            {
                json!({"status": "invalid", "message": "This action takes no arguments."})
            }
            Self::Help => help(),
            Self::Status => match review.status(owner) {
                Outcome::Unavailable => json!({
                    "status": "unavailable",
                    "message": "No custom ACP proposal is available to this run."
                }),
                outcome => outcome.response(),
            },
            Self::Propose => {
                let (Some(received_turn), Some(composer)) =
                    (received_turn, owner.authority.composer_authority.as_deref())
                else {
                    return Ok(unavailable());
                };
                let Some(origin) = setup_rights::origin(wb, caller, &owner.run).filter(|origin| {
                    origin.authority().as_str() == composer && origin.scope() == owner.authority.scope
                }) else {
                    return Ok(unavailable());
                };
                let Some(args @ Value::Object(_)) = args else {
                    return Ok(invalid_proposal());
                };
                let Ok(ProposalArgs { profile }) = ProposalArgs::deserialize(args) else {
                    return Ok(invalid_proposal());
                };
                let Ok(proposal) = validate(profile) else {
                    return Ok(invalid_proposal());
                };
                if proposal.requires_environment() {
                    return Ok(json!({"status": "invalid", "message": ENV_GUIDANCE}));
                }
                let submission = Submission {
                    owner,
                    origin,
                    received_turn,
                };
                review.propose(submission, proposal).response()
            }
        })
    }
}

fn help() -> Value {
    json!({
        "status": "done",
        "proposal_action": PROPOSE,
        "status_action": STATUS,
        "example": EXAMPLE,
        "guidance": [
            "Send the profile as JSON text in args.profile. Use version 1 and protocol acp.",
            "Use the absolute path to an installed executable that speaks ACP over stdin and stdout.",
            "Optional icon: an absolute path to a local SVG or PNG file.",
            "Replace the example path with the exact local path. Use the agent executable directly.",
            "Pass args as an array of literal strings. Avoid shell commands, pipes, and variable expansion.",
            ENV_GUIDANCE,
            "Keep credentials out of the whole proposal, including args. Omit nexusTools to leave Nexus tools off.",
            "Submit the draft during a direct Desktop composer turn.",
            "Ask the person to review the executable and arguments in Desktop. They decide whether to save.",
            "After review, use acp.setup.status. The person can choose when to start a saved profile.",
            "To revoke a profile, find its ID with acp.profiles.list, then use acp.profiles.revoke."
        ],
        "common_errors": [
            "Invalid profile. Check the version, protocol, absolute path and literal args. Omit env.",
            "Profile too large. Shorten the profile so it fits in 64 KiB with defaults included.",
            "Unavailable. Ask the person to complete setup in Desktop.",
            "Conflict. Ask the person to inspect pending drafts or existing profiles before proposing again.",
            "Already saved or name taken. Use the saved profile, revoke it first, or choose a distinct name as directed."
        ]
    })
}

fn eligible(record: &ThreadRecord) -> bool {
    let summary = &record.summary;
    summary.agent != SessionAgent::Acp
        && summary.orchestration
        && summary.parent_thread_id.is_none()
        && summary.depth == 0
        && !summary.side_chat
        && !summary.archived
}

fn eligible_caller(wb: &Workbench, caller: &str, authority: &Authority, choice_identity: Option<&str>) -> bool {
    eligible_session(wb, caller, choice_identity).is_ok_and(|record| record.scope.scope() == authority.scope)
}

fn eligible_session(wb: &Workbench, caller: &str, choice_identity: Option<&str>) -> Result<ThreadRecord, Unavailable> {
    let record = wb.record(caller).map_err(|_| Unavailable::NotReady)?;
    if wb.inner.host.cloud_session(caller).is_some() || !eligible(&record) {
        return Err(Unavailable::Session);
    }
    if setup_rights::mode(wb, &record).ok_or(Unavailable::NotReady)? == PermissionMode::Plan {
        return Err(Unavailable::PlanMode);
    }
    if !wb.in_scope(&record.scope) || wb.inner.host.session_choice_identity().as_deref() != choice_identity {
        return Err(Unavailable::Account);
    }
    Ok(record)
}

fn context(wb: &Workbench, caller: &str, grant: Option<&Grant>) -> Result<(Arc<dyn Review>, Owner), Unavailable> {
    let review = wb.inner.host.acp_setup()?;
    let grant = grant.ok_or(Unavailable::NotReady)?;
    let authority = review.authority();
    let record = eligible_session(wb, caller, grant.choice_identity.as_deref())?;
    if grant.toolsets.app != AppActions::Full {
        return Err(Unavailable::Session);
    }
    let authority = authority?;
    if record.scope.scope() != authority.scope {
        return Err(Unavailable::Account);
    }
    let owner = Owner {
        workbench: Arc::downgrade(&wb.inner),
        session: caller.into(),
        run: grant.agent_id.clone(),
        choice_identity: grant.choice_identity.clone(),
        authority,
    };
    let live = wb.live(caller).ok_or(Unavailable::NotReady)?;
    if !owner.holds_grant(&live.state()) {
        return Err(Unavailable::NotReady);
    }
    Ok((review, owner))
}

/// Pin the turn at RPC ingress before the blocking validation can take time.
pub(crate) fn received_turn(wb: &Workbench, caller: &str, grant: Option<&Grant>) -> Option<String> {
    let run = &grant.filter(|grant| grant.toolsets.app == AppActions::Full)?.agent_id;
    let live = wb.live(caller)?;
    let state = live.state();
    let turn = state.turns.front()?;
    (state.grant.as_ref().is_some_and(|grant| grant.agent_id == *run) && turn.phase == TurnPhase::Active)
        .then(|| turn.id.clone())
}

pub(crate) async fn available(wb: &Workbench, caller: &str, grant: Option<&Grant>) -> bool {
    let Some(grant) = grant.filter(|grant| grant.toolsets.app == AppActions::Full).cloned() else {
        return false;
    };
    let wb = wb.clone();
    let caller = caller.to_owned();
    nexus_task::spawn_blocking(move || available_now(&wb, &caller, Some(&grant)))
        .await
        .unwrap_or(false)
}

pub(crate) fn available_now(wb: &Workbench, caller: &str, grant: Option<&Grant>) -> bool {
    context(wb, caller, grant).is_ok()
}

#[cfg(test)]
mod tests;
