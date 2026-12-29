//! The person's authority and review surface for agent-assisted local ACP setup.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use futures::channel::mpsc;
use nexus_task::SpawnBoxed;
use nexus_workbench::{
    acp_profile::{
        LocalScope, ProfileId,
        setup::{OwnerEpoch, Preview, Proposal, ProposalReview, Proposals, SaveError, Ticket},
    },
    app_actions::acp_setup::{Authority, Outcome, Owner, Review, RevokeTarget, Submission, Unavailable},
};
use uuid::Uuid;

use super::{Access, Setup};

mod decline;
mod origin;
mod queue;
mod runtime_owner;
mod save;
pub use decline::AcpProposalDecline;
pub use origin::AcpProposalOrigin;
use queue::{Receipts, Refusal, Run, message};
pub use save::{AcpProposalSave, AcpProposalSaveError, AcpProposalSavePreview};

/// How often a proposal waits for whoever holds the queue, before it is refused.
const BUSY_TRIES: usize = 100;
const UNAVAILABLE: &str = "Custom ACP proposal review is unavailable.";
const STALE: &str = "This proposal is no longer available. Ask the current session to propose it again.";

type Signal = Arc<Mutex<mpsc::Sender<()>>>;

/// The account whose agents these are.
pub struct AccountBinding<A> {
    scope: String,
    user: Uuid,
    organization: String,
    access: A,
    installation: Option<Uuid>,
}

struct Surface {
    id: Uuid,
    signal: Signal,
    receiver_check: mpsc::Sender<()>,
}

struct Control<A> {
    epoch: Uuid,
    account: Option<AccountBinding<A>>,
    surface: Option<Surface>,
    runtime: runtime_owner::Admission,
    receipts: Receipts,
    runs: super::acp_runs::Runs,
    /// By scope: the same person's live agents of an organization they switched away from, with the sign-in they go on
    /// under ([`Access::held`]). They come back to `runs` when that organization binds again.
    kept: HashMap<String, (AccountBinding<A>, super::acp_runs::Runs)>,
}

impl<A: Access> AccountBinding<A> {
    /// `scope` is the engine's scope of `user`'s sessions, and `organization` the lasting id of its organization.
    pub fn new(scope: String, user: Uuid, organization: String, access: A) -> Self {
        Self {
            scope,
            user,
            organization,
            access,
            installation: None,
        }
    }

    fn current(&self) -> bool {
        self.access.current()
    }

    fn local_scope(&self) -> Option<LocalScope> {
        Some(LocalScope {
            installation: self.installation?,
            user: self.user,
        })
    }
}

impl<A: Access> Control<A> {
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

    fn replace_account(&mut self, mut account: Option<AccountBinding<A>>) {
        let renewed = match self.account.as_mut().zip(account.as_ref()) {
            Some((current, next))
                if current.scope == next.scope
                    && current.user == next.user
                    && current.organization == next.organization =>
            {
                current.access.renew(&next.access).then_some(current.user)
            }
            _ => None,
        };
        if renewed.is_some() || (self.account.is_none() && account.is_none()) {
            self.keep_held(renewed);
            return;
        }
        // The agents of the account before go on while their sign-in holds ([`Access::held`]).
        if let Some(before) = self.account.take()
            && before.access.held()
            && before.local_scope().is_some()
        {
            let mut runs = std::mem::take(&mut self.runs);
            if let Some((_, older)) = self.kept.remove(&before.scope) {
                runs.extend(older);
            }
            self.kept.insert(before.scope.clone(), (before, runs));
        }
        self.keep_held(account.as_ref().map(|next| next.user));
        let back = account.as_ref().and_then(|next| self.kept.remove(&next.scope));
        // The agents that come back go on under the new sign-in before it is admitted, so it takes on the
        // installation they ran under. Its admission checks that installation again.
        if let Some((next, (kept, _))) = account.as_mut().zip(back.as_ref())
            && next.installation.is_none()
            && next.user == kept.user
        {
            next.installation = kept.installation;
        }
        self.runs = back.map(|(_, runs)| runs).unwrap_or_default();
        self.account = account;
        self.runtime = runtime_owner::Admission::Pending;
        self.epoch = Uuid::new_v4();
    }

    /// Lets go of each kept agent whose sign-in no longer holds, or that is not `user`'s, or that ended.
    fn keep_held(&mut self, user: Option<Uuid>) {
        self.kept.retain(|_, (binding, runs)| {
            runs.retain(|_, process| !process.is_finished());
            !runs.is_empty() && binding.access.held() && user.is_none_or(|user| binding.user == user)
        });
    }

    /// The sessions whose agents go on: the account's own and the kept ones.
    fn live_sessions(&self) -> HashSet<String> {
        let kept = self.kept.values().flat_map(|(_, runs)| runs.iter());
        let live = self
            .runs
            .iter()
            .chain(kept)
            .filter(|(_, process)| !process.is_finished());
        live.map(|(id, _)| id.clone()).collect()
    }

    fn reset_account(&mut self, account: Option<AccountBinding<A>>) {
        self.runs.clear();
        self.kept.clear();
        self.account = account;
        self.runtime = runtime_owner::Admission::Pending;
        self.epoch = Uuid::new_v4();
    }
}

/// Why this program offers no custom agents, or None.
pub fn startup_blocker(supported: bool, enabled: bool, service: bool) -> Option<Unavailable> {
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

/// One engine's custom agents: what waits for a review, who is signed in, and what runs.
pub struct Adapter<A> {
    setup: Setup,
    control: Mutex<Control<A>>,
    proposals: Proposals<Arc<Run>>,
    runtime_owner: runtime_owner::Owner,
}

impl<A: Access> Adapter<A> {
    /// What an agent may ask for. Refused under a managed policy.
    pub fn review(self: &Arc<Self>) -> Result<Arc<dyn Review>, Unavailable> {
        if !(self.setup.allowed)() {
            return Err(Unavailable::ManagedInstall);
        }
        Ok(self.clone())
    }

    pub fn new(setup: Setup) -> Self {
        Self {
            setup,
            control: Mutex::new(Control {
                epoch: Uuid::new_v4(),
                account: None,
                surface: None,
                runtime: runtime_owner::Admission::Pending,
                receipts: Receipts::default(),
                runs: Default::default(),
                kept: HashMap::new(),
            }),
            proposals: Proposals::default(),
            runtime_owner: runtime_owner::Owner::default(),
        }
    }

    /// Bind the account that signed in, or none. An answer needs [`Adapter::transition`] before its agents run.
    /// `withdraw` runs when the account before it leaves.
    pub fn set_account(&self, account: Option<AccountBinding<A>>, withdraw: impl FnOnce()) -> Option<Uuid> {
        self.set_account_keeping(account, |_| withdraw())
    }

    /// [`Adapter::set_account`]. The agents of the account before go on while its sign-in holds ([`Access::held`]),
    /// and come back when it binds again. `withdraw` gets the sessions whose agents go on, and stops every other one:
    /// it runs when the account before leaves, and when a kept agent's sign-in stops holding.
    pub fn set_account_keeping(
        &self,
        account: Option<AccountBinding<A>>,
        withdraw: impl FnOnce(&HashSet<String>),
    ) -> Option<Uuid> {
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
        let live_before = control.live_sessions();
        if poisoned {
            control.reset_account(account);
        } else {
            control.replace_account(account);
        }
        let live = control.live_sessions();
        if old == control.epoch {
            // A sign-out or another person: the agents kept for the sign-in before end.
            if live != live_before {
                withdraw(&live);
            }
            return (control.runtime == runtime_owner::Admission::Pending && control.account.is_some()).then_some(old);
        }
        withdraw(&live);
        self.proposals.set_owner(control.owner());
        control.receipts = Receipts::default();
        self.control.clear_poison();
        Some(control.epoch)
    }

    /// Read this installation's identity in the background once an account and a review surface are here.
    pub fn prepare(self: &Arc<Self>, runtime: &tokio::runtime::Handle) {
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
        if !(self.setup.allowed)() {
            return Err(UNAVAILABLE.into());
        }
        let installation = self.setup.registry.installation(&self.setup.data)?;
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
            let _auth = self.setup.account_switch.try_read().map_err(|_| BUSY)?;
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

impl<A: Access> Adapter<A> {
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
        proposal: &Result<Proposal, Outcome>,
    ) -> Result<(Outcome, Signal), Refusal> {
        // The active Workbench turn is locked here, so nothing here waits for another lock.
        let _auth = self.setup.account_switch.try_read()?;
        let mut control = self.control.try_lock()?;
        let (current, surface) = control.current().ok_or(Refusal::Unavailable)?;
        if !current.same_epoch(authority) {
            return Err(Refusal::Unavailable);
        }
        let signal = surface.signal.clone();
        let Control { account, receipts, .. } = &mut *control;
        account
            .as_ref()
            .ok_or(Refusal::Unavailable)?
            .access
            .with_composer_authority(&current.scope, |current_composer| {
                if current_composer != expected_composer {
                    return Err(Refusal::Unavailable);
                }
                let outcome = match proposal {
                    Ok(proposal) => receipts.submit(&self.proposals, &current, run, proposal.clone())?,
                    Err(refusal) => refusal.clone(),
                };
                Ok((outcome, signal))
            })
            .ok_or(Refusal::Unavailable)?
    }

    /// Waits for whoever made [`Adapter::enqueue`] busy. Call with no turn locked, on a thread that may block: agents'
    /// app actions run on one.
    fn wait_for_queue(&self, authority: &Authority) {
        drop(self.setup.account_switch.read());
        drop(self.control.lock());
        self.proposals.pending(owner_epoch(authority));
    }
}

impl<A: Access> Review for Adapter<A> {
    fn authority(&self) -> Result<Authority, Unavailable> {
        let control = self.control.lock().map_err(|_| Unavailable::NotReady)?;
        let (mut authority, _) = control.review_authority()?;
        let account = control.account.as_ref().ok_or(Unavailable::Account)?;
        authority.composer_authority = account.access.with_composer_authority(&authority.scope, str::to_owned);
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
        for _ in 0..BUSY_TRIES {
            let mut queued = Err(Refusal::Unavailable);
            submission.clone().admit(&authority, |owner| {
                queued = self.enqueue(&authority, composer, Run::new(owner), &proposal);
                Outcome::Unavailable
            });
            match queued {
                Ok((outcome, signal)) => return notify_pending(outcome, &signal),
                Err(Refusal::Unavailable) => return Outcome::Unavailable,
                // Our own look at the queue, or a sign-in that is renewed, holds it for a moment.
                Err(Refusal::Busy) => self.wait_for_queue(&authority),
            }
        }
        Outcome::Unavailable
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

impl<A: Access> Adapter<A> {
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
    /// The id of the proposal, as in [`AcpProposalSurface::waiting`].
    pub fn proposal(&self) -> Uuid {
        self.review.ticket().id()
    }

    pub fn preview(&self) -> &Preview {
        self.review.preview()
    }
}

/// Hold while the app can present and resolve proposals. Dropping it withdraws the authority.
pub struct AcpProposalSurface<A: Access> {
    adapter: Arc<Adapter<A>>,
    runtime: tokio::runtime::Handle,
    workbench: nexus_workbench::Workbench,
    id: Uuid,
}

impl<A: Access> AcpProposalSurface<A> {
    /// The one surface of `adapter`, and a signal when a proposal waits. None while another is mounted.
    pub fn mount(
        adapter: &Arc<Adapter<A>>,
        runtime: &tokio::runtime::Handle,
        workbench: &nexus_workbench::Workbench,
    ) -> Option<(Self, mpsc::Receiver<()>)> {
        let (id, receiver) = adapter.mount()?;
        adapter.prepare(runtime);
        Some((
            Self {
                adapter: adapter.clone(),
                runtime: runtime.clone(),
                workbench: workbench.clone(),
                id,
            },
            receiver,
        ))
    }

    /// Release the surface even when a background task still holds its handle.
    pub fn deactivate(&self) {
        self.adapter.unmount(self.id);
    }

    async fn work<T: Send + 'static>(
        &self,
        action: impl FnOnce(&Adapter<A>, Uuid) -> Result<T, &'static str> + Send + 'static,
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

impl<A: Access> Drop for AcpProposalSurface<A> {
    fn drop(&mut self) {
        self.deactivate();
    }
}

fn owner_epoch(authority: &Authority) -> OwnerEpoch {
    OwnerEpoch::new(authority.local_scope, authority.epoch)
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "moved whole from a crate without this lint")]
mod tests;
