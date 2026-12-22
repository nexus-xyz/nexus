//! Desktop authority and review surface for agent-assisted local ACP setup.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use futures::channel::mpsc;
use nexus_desktop_gateway::{Account, account::AccountGateway, backend::ExecutionAuthority};
use nexus_task::SpawnBoxed;
use nexus_workbench::{
    acp_profile::{
        LocalScope, ProfileId,
        setup::{OwnerEpoch, Preview, Proposal, ProposalReview, Proposals, SaveError, Ticket},
    },
    app_actions::acp_setup::{Authority, Outcome, Owner, Review, RevokeTarget, Submission, Unavailable},
};
use uuid::Uuid;

use super::{CodeRunner, mcp_setup};
use crate::services::{config, local_acp};

mod decline;
mod origin;
mod queue;
pub(super) mod runtime_owner;
#[cfg(all(feature = "test-support", target_os = "linux"))]
pub use runtime_owner::picker_fixture::PickerFixture;
mod save;
use crate::backend::SESSION_AUTH_TRANSITION;
pub use decline::AcpProposalDecline;
pub use origin::AcpProposalOrigin;
use queue::{Receipts, Run, message};
pub use save::{AcpProposalSave, AcpProposalSaveError, AcpProposalSavePreview};

const UNAVAILABLE: &str = "Custom ACP proposal review is unavailable.";
const STALE: &str = "This proposal is no longer available. Ask the current session to propose it again.";

type Signal = Arc<Mutex<mpsc::Sender<()>>>;

struct AccountBinding {
    scope: String,
    user: Uuid,
    organization: String,
    composer_account: AccountGateway,
    execution: ExecutionAuthority,
    installation: Option<Uuid>,
}

struct Surface {
    id: Uuid,
    signal: Signal,
    receiver_check: mpsc::Sender<()>,
}

struct Control {
    epoch: Uuid,
    account: Option<AccountBinding>,
    surface: Option<Surface>,
    runtime: runtime_owner::Admission,
    receipts: Receipts,
    runs: super::acp_runs::Runs,
}

impl AccountBinding {
    fn current(&self) -> bool {
        self.execution.current() && self.composer_account.current()
    }

    fn local_scope(&self) -> Option<LocalScope> {
        Some(LocalScope {
            installation: self.installation?,
            user: self.user,
        })
    }
}

impl Control {
    fn owner(&self) -> Option<OwnerEpoch> {
        Some(OwnerEpoch::new(self.account.as_ref()?.local_scope()?, self.epoch))
    }

    fn current(&self) -> Option<(Authority, &Surface)> {
        self.review_authority().ok()
    }

    fn review_authority(&self) -> Result<(Authority, &Surface), Unavailable> {
        let account = self
            .account
            .as_ref()
            .filter(|account| account.current())
            .ok_or(Unavailable::Account)?;
        let surface = self
            .surface
            .as_ref()
            .filter(|surface| !surface.receiver_check.is_closed())
            .ok_or(Unavailable::ReviewSurface)?;
        Ok((
            Authority {
                scope: account.scope.clone(),
                local_scope: account.local_scope().ok_or(Unavailable::LocalStorage)?,
                epoch: self.epoch,
                composer_authority: None,
            },
            surface,
        ))
    }

    fn replace_account(&mut self, account: Option<AccountBinding>) {
        if let Some((current, next)) = self.account.as_mut().zip(account.as_ref())
            && current.execution.current()
            && next.execution.current()
            && current.scope == next.scope
            && current.user == next.user
            && current.organization == next.organization
            && current.composer_account.same_sign_in(&next.composer_account)
        {
            current.execution = next.execution.clone();
            return;
        }
        self.reset_account(account);
    }

    fn reset_account(&mut self, account: Option<AccountBinding>) {
        self.runs.clear();
        self.account = account;
        self.runtime = runtime_owner::Admission::Pending;
        self.epoch = Uuid::new_v4();
    }
}

fn startup_blocker(supported: bool, enabled: bool, service: bool) -> Option<Unavailable> {
    if !supported {
        Some(Unavailable::Platform)
    } else if !enabled {
        Some(Unavailable::FlagOff)
    } else if service {
        Some(Unavailable::ServiceMode)
    } else {
        None
    }
}

fn desktop_setup_blocker(service: bool) -> Option<Unavailable> {
    startup_blocker(config::LOCAL_ACP_SUPPORTED, config::local_acp_enabled(), service)
}

#[cfg(unix)]
pub(crate) fn desktop_service_blocker() -> Unavailable {
    desktop_setup_blocker(true).unwrap_or(Unavailable::ServiceMode)
}

pub(super) struct Adapter {
    dir: PathBuf,
    composer: mcp_setup::Slot,
    control: Mutex<Control>,
    proposals: Proposals<Arc<Run>>,
    runtime_owner: runtime_owner::Owner,
}

impl Adapter {
    pub(super) fn enabled(data: &Path, disk: bool, composer: mcp_setup::Slot) -> Result<Arc<Self>, Unavailable> {
        if let Some(reason) = desktop_setup_blocker(false) {
            return Err(reason);
        }
        if !disk {
            return Err(if local_acp::allowed_policy() {
                Unavailable::LocalStorage
            } else {
                Unavailable::ManagedInstall
            });
        }
        Ok(Arc::new(Self::new(data.to_path_buf(), composer)))
    }

    pub(super) fn review(self: &Arc<Self>) -> Result<Arc<dyn Review>, Unavailable> {
        if !self.runtime_owner.allowed_policy() {
            return Err(Unavailable::ManagedInstall);
        }
        Ok(self.clone())
    }

    fn new(dir: PathBuf, composer: mcp_setup::Slot) -> Self {
        Self {
            dir,
            composer,
            control: Mutex::new(Control {
                epoch: Uuid::new_v4(),
                account: None,
                surface: None,
                runtime: runtime_owner::Admission::Pending,
                receipts: Receipts::default(),
                runs: Default::default(),
            }),
            proposals: Proposals::default(),
            runtime_owner: runtime_owner::Owner::default(),
        }
    }

    fn set_account(&self, account: Option<AccountBinding>, withdraw: impl FnOnce()) -> Option<Uuid> {
        let (mut control, poisoned) = match self.control.lock() {
            Ok(control) => (control, false),
            Err(error) => (error.into_inner(), true),
        };
        if matches!(
            control.runtime,
            runtime_owner::Admission::Updating | runtime_owner::Admission::Closed
        ) {
            return None;
        }
        let old = control.epoch;
        if poisoned {
            control.reset_account(account);
        } else {
            if control.account.is_none() && account.is_none() {
                return None;
            }
            control.replace_account(account);
        }
        if old == control.epoch {
            return (control.runtime == runtime_owner::Admission::Pending).then_some(old);
        }
        withdraw();
        self.proposals.set_owner(control.owner());
        control.receipts = Receipts::default();
        self.control.clear_poison();
        Some(control.epoch)
    }

    fn prepare(self: &Arc<Self>, runtime: &tokio::runtime::Handle) {
        let Some(epoch) = self.control.lock().ok().and_then(|control| {
            control.surface.as_ref()?;
            let account = control.account.as_ref()?;
            (account.installation.is_none() && account.current()).then_some(control.epoch)
        }) else {
            return;
        };
        let adapter = self.clone();
        runtime.spawn_blocking_boxed(move || {
            if let Err(error) = adapter.prepare_installation(epoch) {
                log::debug!("local ACP installation: {error}");
            }
        });
    }

    fn prepare_installation(&self, epoch: Uuid) -> Result<(), String> {
        if !self.runtime_owner.allowed_policy() {
            return Err(UNAVAILABLE.into());
        }
        let installation = local_acp::installation(&self.dir)?;
        let mut control = self.control.lock().map_err(|_| UNAVAILABLE)?;
        if control.epoch == epoch
            && let Some(account) = control.account.as_mut().filter(|account| account.current())
            && account.installation.is_none()
        {
            account.installation = Some(installation);
            self.proposals.set_owner(control.owner());
        }
        Ok(())
    }

    fn checked_authority(&self) -> Result<Authority, &'static str> {
        let authority = self.authority().map_err(|_| UNAVAILABLE)?;
        if self.checked_installation().ok() != Some(authority.local_scope.installation) {
            return Err(UNAVAILABLE);
        }
        Ok(authority)
    }

    fn live_pending(&self, authority: &Authority) -> Result<(Ticket, Arc<Run>), &'static str> {
        let owner = owner_epoch(authority);
        let (ticket, run) = self.proposals.pending(owner).ok_or(STALE)?;
        if run.authorize(authority, || ()).is_none() {
            // Serialize removal with admission so discarded drafts never accumulate receipts.
            let mut control = self.control.lock().map_err(|_| UNAVAILABLE)?;
            if let Some(discarded) = self.proposals.discard_pending(owner, ticket) {
                control.receipts.discard(&discarded);
            }
            return Err(STALE);
        }
        Ok((ticket, run))
    }

    fn resolve_review(
        &self,
        authority: &Authority,
        surface: Uuid,
        ticket: Ticket,
    ) -> Result<ProposalReview, &'static str> {
        let reservation = {
            let control = self.control.lock().map_err(|_| UNAVAILABLE)?;
            let (current, active) = control.current().ok_or(STALE)?;
            if active.id != surface || !current.same_epoch(authority) {
                return Err(STALE);
            }
            self.proposals
                .reserve_review(owner_epoch(authority), ticket)
                .map_err(message)?
        };
        self.proposals.resolve_review(reservation).map_err(message)
    }

    fn checked_review(&self, surface: Uuid, review: &AcpProposalReview) -> Result<(), &'static str> {
        let authority = self.surface_authority(surface)?;
        if review.surface != surface
            || !review.authority.same_epoch(&authority)
            || self.live_pending(&authority)?.0 != review.review.ticket()
        {
            return Err(STALE);
        }
        Ok(())
    }

    fn accept<T>(
        &self,
        authority: &Authority,
        surface: Uuid,
        run: &Run,
        decide: impl FnOnce() -> Result<T, SaveError>,
    ) -> Result<T, SaveError> {
        run.authorize(authority, || {
            const BUSY: SaveError = SaveError::Retryable("Review is busy. Try again.");
            let _auth = SESSION_AUTH_TRANSITION.try_read().map_err(|_| BUSY)?;
            let control = self.control.try_lock().map_err(|_| BUSY)?;
            let (current, active) = control.current().ok_or(SaveError::Stale)?;
            if active.id != surface || !current.same_epoch(authority) {
                return Err(SaveError::Stale);
            }
            decide()
        })
        .ok_or(SaveError::Stale)?
    }

    fn decline(
        &self,
        authority: &Authority,
        surface: Uuid,
        ticket: Ticket,
        reject: impl FnOnce() -> Result<Arc<Run>, SaveError>,
    ) -> Result<(), &'static str> {
        let (pending, run) = self.live_pending(authority)?;
        if pending != ticket {
            return Err(STALE);
        }
        self.accept(authority, surface, &run, reject)
            .map_err(message)?
            .record(Outcome::Declined);
        Ok(())
    }

    fn surface_authority(&self, surface: Uuid) -> Result<Authority, &'static str> {
        let authority = self.checked_authority()?;
        let control = self.control.lock().map_err(|_| UNAVAILABLE)?;
        let (current, active) = control.current().ok_or(UNAVAILABLE)?;
        (active.id == surface && current.same_epoch(&authority))
            .then_some(authority)
            .ok_or(STALE)
    }
}

impl Adapter {
    fn check_proposal(&self, authority: &Authority, proposal: Proposal) -> Result<Proposal, Outcome> {
        let (_, profiles) = self
            .read_profiles(authority.epoch, authority.local_scope.installation)
            .map_err(|_| Outcome::Unavailable)?;
        match proposal.conflict(owner_epoch(authority), &profiles) {
            Some(conflict) => Err(Outcome::ProfileConflict(conflict)),
            None => Ok(proposal),
        }
    }

    fn enqueue(
        &self,
        authority: &Authority,
        expected_composer: &str,
        run: Arc<Run>,
        proposal: Result<Proposal, Outcome>,
    ) -> Option<(Outcome, Signal)> {
        // The active Workbench turn is locked here. Refuse a busy local queue.
        let _auth = SESSION_AUTH_TRANSITION.try_read().ok()?;
        let mut control = self.control.try_lock().ok()?;
        let (current, surface) = control.current()?;
        if !current.same_epoch(authority) {
            return None;
        }
        let signal = surface.signal.clone();
        let account = control.account.as_ref()?.composer_account.clone();
        self.composer
            .with_composer_authority(&account, &current.scope, |current_composer| {
                if current_composer != expected_composer {
                    return None;
                }
                let outcome = match proposal {
                    Ok(proposal) => control.receipts.submit(&self.proposals, &current, run, proposal),
                    Err(refusal) => refusal,
                };
                Some((outcome, signal))
            })?
    }
}

impl Review for Adapter {
    fn authority(&self) -> Result<Authority, Unavailable> {
        let control = self.control.lock().map_err(|_| Unavailable::NotReady)?;
        let (mut authority, _) = control.review_authority()?;
        let account = &control.account.as_ref().ok_or(Unavailable::Account)?.composer_account;
        authority.composer_authority = self
            .composer
            .with_composer_authority(account, &authority.scope, str::to_owned);
        Ok(authority)
    }

    fn revoke_target(&self, authority: &Authority, id: ProfileId) -> Result<Option<RevokeTarget>, String> {
        self.read_revocation_target(authority, id)
    }

    fn revoke_profile(
        &self,
        wb: &nexus_workbench::Workbench,
        authority: &Authority,
        target: &RevokeTarget,
    ) -> Result<(), String> {
        self.apply_revocation(wb, authority, target)
    }

    fn propose(&self, submission: Submission, proposal: Proposal) -> Outcome {
        let Ok(authority) = self.checked_authority() else {
            return Outcome::Unavailable;
        };
        let Some(composer) = authority.composer_authority.as_deref() else {
            return Outcome::Unavailable;
        };
        // Read the registry and resolve commands before taking the live turn lock.
        let proposal = self.check_proposal(&authority, proposal);
        // Discard only the exact ticket of a run that has ended.
        let _ = self.live_pending(&authority);
        let mut signal = None;
        let outcome = submission.admit(&authority, |owner| {
            let Some((outcome, sender)) = self.enqueue(&authority, composer, Run::new(owner), proposal) else {
                return Outcome::Unavailable;
            };
            if matches!(outcome, Outcome::Pending) {
                signal = Some(sender);
            }
            outcome
        });
        match signal {
            Some(signal) => notify_pending(outcome, &signal),
            None => outcome,
        }
    }

    fn status(&self, owner: Owner) -> Outcome {
        let Ok(authority) = self.checked_authority() else {
            return Outcome::Unavailable;
        };
        if !owner.is_current(&authority) {
            return Outcome::Unavailable;
        }
        self.status_for(&authority, &Run::new(owner).origin)
    }
}

impl Adapter {
    fn status_for(&self, authority: &Authority, origin: &queue::Origin) -> Outcome {
        let Ok(control) = self.control.lock() else {
            return Outcome::Unavailable;
        };
        if !control
            .current()
            .is_some_and(|(current, _)| current.same_epoch(authority))
        {
            return Outcome::Unavailable;
        }
        control.receipts.status(origin)
    }

    fn mount(&self) -> Option<(Uuid, mpsc::Receiver<()>)> {
        let (sender, receiver) = mpsc::channel(0);
        let id = Uuid::new_v4();
        let signal = Arc::new(Mutex::new(sender.clone()));
        let pending = {
            let mut control = self.control.lock().ok()?;
            if control.surface.is_some() {
                return None;
            }
            control.surface = Some(Surface {
                id,
                signal: signal.clone(),
                receiver_check: sender,
            });
            control
                .owner()
                .and_then(|owner| self.proposals.pending(owner))
                .is_some()
        };
        if pending {
            notify_pending(Outcome::Pending, &signal);
        }
        Some((id, receiver))
    }

    fn unmount(&self, id: Uuid) {
        if let Ok(mut control) = self.control.lock()
            && control.surface.as_ref().is_some_and(|s| s.id == id)
        {
            control.surface = None;
        }
    }
}

fn notify_pending(outcome: Outcome, signal: &Signal) -> Outcome {
    if !matches!(outcome, Outcome::Pending) {
        return outcome;
    }
    let Ok(mut signal) = signal.lock() else {
        return Outcome::Unavailable;
    };
    // A full channel already has a notification. A closed channel withdraws authority.
    match signal.try_send(()) {
        Ok(()) => Outcome::Pending,
        Err(error) if error.is_full() => Outcome::Pending,
        Err(_) => Outcome::Unavailable,
    }
}

#[derive(Clone)]
pub struct AcpProposalReview {
    authority: Authority,
    surface: Uuid,
    review: Arc<ProposalReview>,
}

impl AcpProposalReview {
    pub fn preview(&self) -> &Preview {
        self.review.preview()
    }
}

/// Hold while Desktop can present and resolve proposals. Dropping it withdraws the authority.
pub struct AcpProposalSurface {
    adapter: Arc<Adapter>,
    runtime: tokio::runtime::Handle,
    workbench: nexus_workbench::Workbench,
    id: Uuid,
}

impl AcpProposalSurface {
    /// Release the surface even when a background task still holds its handle.
    pub fn deactivate(&self) {
        self.adapter.unmount(self.id);
    }

    async fn work<T: Send + 'static>(
        &self,
        action: impl FnOnce(&Adapter, Uuid) -> Result<T, &'static str> + Send + 'static,
    ) -> Result<T, String> {
        let adapter = self.adapter.clone();
        let surface = self.id;
        self.runtime
            .spawn_blocking_boxed(move || action(&adapter, surface))
            .await
            .map_err(|_| UNAVAILABLE)?
            .map_err(str::to_owned)
    }

    /// A hint for showing a retry action after a failed load. Decisions recheck authority.
    pub async fn has_pending(&self) -> bool {
        self.work(|adapter, surface| {
            let control = adapter.control.lock().map_err(|_| UNAVAILABLE)?;
            Ok(control.surface.as_ref().is_some_and(|active| active.id == surface)
                && control
                    .owner()
                    .is_some_and(|owner| adapter.proposals.pending(owner).is_some()))
        })
        .await
        .unwrap_or(true)
    }

    pub async fn review_pending(&self) -> Result<AcpProposalReview, String> {
        self.work(|adapter, surface| {
            let authority = adapter.surface_authority(surface)?;
            let (ticket, _) = adapter.live_pending(&authority)?;
            let review = adapter.resolve_review(&authority, surface, ticket)?;
            let review = AcpProposalReview {
                authority,
                surface,
                review: Arc::new(review),
            };
            adapter.checked_review(surface, &review)?;
            Ok(review)
        })
        .await
    }

    pub async fn decline(&self, review: AcpProposalReview) -> Result<(), String> {
        self.work(move |adapter, surface| {
            adapter.checked_review(surface, &review)?;
            adapter.decline(&review.authority, surface, review.review.ticket(), || {
                adapter
                    .proposals
                    .decline(owner_epoch(&review.authority), &review.review)
            })
        })
        .await
    }
}

impl Drop for AcpProposalSurface {
    fn drop(&mut self) {
        self.deactivate();
    }
}

impl CodeRunner {
    pub fn install_acp_proposal_review(&self) -> Option<(AcpProposalSurface, mpsc::Receiver<()>)> {
        let adapter = self.host.acp_proposals.as_ref().ok()?;
        let (id, receiver) = adapter.mount()?;
        adapter.prepare(&self.runtime);
        Some((
            AcpProposalSurface {
                adapter: adapter.clone(),
                runtime: self.runtime.clone(),
                workbench: self.api.workbench().clone(),
                id,
            },
            receiver,
        ))
    }

    /// Accept the trusted account read for the runner's current Gateway and scope.
    pub fn set_acp_proposal_account(
        &self,
        account: &Account,
        gateway: &str,
        accepted: Option<(ExecutionAuthority, AccountGateway)>,
    ) {
        let Ok(adapter) = &self.host.acp_proposals else {
            return;
        };
        // Verify the execution epoch against the backend that owns this account handle.
        let accepted = accepted.filter(|(execution, account)| account.execution_window(execution).is_some());
        {
            let Ok(sign_in) = self.host.sign_in.read() else { return };
            let Ok(scope) = self.host.scope.read() else { return };
            let binding = || {
                let expected = format!("{gateway}|{}", account.org);
                let (execution, composer_account) = accepted.filter(|(execution, composer_account)| {
                    execution.current()
                        && composer_account.current()
                        && composer_account.url() == gateway
                        && sign_in.gateway == gateway
                        && scope.as_str() == expected
                })?;
                let person = account.person_id.as_ref().filter(|id| !id.is_empty())?;
                let organization = account.org_id.clone().filter(|id| !id.is_empty())?;
                Some(AccountBinding {
                    scope: expected,
                    user: local_acp::person_id(person),
                    organization,
                    composer_account,
                    execution,
                    installation: None,
                })
            };
            self.update_acp_account(adapter, binding());
        }
        adapter.prepare(&self.runtime);
    }

    pub fn clear_acp_proposal_account(&self) {
        if let Ok(adapter) = &self.host.acp_proposals {
            self.update_acp_account(adapter, None);
        }
    }
}

fn owner_epoch(authority: &Authority) -> OwnerEpoch {
    OwnerEpoch::new(authority.local_scope, authority.epoch)
}

#[cfg(test)]
mod tests;
