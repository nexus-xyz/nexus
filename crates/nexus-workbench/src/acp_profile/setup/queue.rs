use super::{OwnerEpoch, Preview, Proposal, ProposalReview, SubmitError, resolve};
use crate::acp_profile::ProfileConflict;
use std::{
    collections::BTreeSet,
    sync::{Mutex, MutexGuard, TryLockError},
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(Uuid);

impl Ticket {
    pub fn id(self) -> Uuid {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    Stale,
    PreviewChanged,
    Retryable(&'static str),
    Conflict(ProfileConflict),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Generation {
    pub ticket: Ticket,
    id: Uuid,
}

impl Generation {
    pub fn new(ticket: Ticket) -> Self {
        Self {
            ticket,
            id: Uuid::new_v4(),
        }
    }
}

#[derive(PartialEq, Eq)]
enum Phase {
    Pending(Option<Generation>),
    Saving(Generation),
}

/// Reserve a generation while Desktop still holds the current surface.
pub struct ReviewReservation {
    owner: OwnerEpoch,
    generation: Generation,
}

pub(super) struct Pending<O> {
    ticket: Ticket,
    pub origin: O,
    pub proposal: Proposal,
    phase: Phase,
}

impl<O> Pending<O> {
    pub fn invalidate(&mut self) {
        self.phase = Phase::Pending(None);
    }

    pub fn start_review(&mut self, generation: Generation) {
        self.phase = Phase::Pending(Some(generation));
    }
}

enum Decision {
    Completed,
    Declined,
}

// Reserve one decision slot on admission. Closing a window never resets history.
pub(super) const MAX_DECISIONS_PER_EPOCH: usize = 64;

pub(super) struct State<O> {
    owner: Option<OwnerEpoch>,
    pending: Option<Pending<O>>,
    declined: BTreeSet<[u8; 32]>,
    decision_count: usize,
}

impl<O> State<O> {
    fn new(owner: Option<OwnerEpoch>) -> Self {
        Self {
            owner,
            pending: None,
            declined: BTreeSet::new(),
            decision_count: 0,
        }
    }

    fn find(&mut self, owner: OwnerEpoch, ticket: Ticket) -> Result<&mut Pending<O>, SaveError> {
        self.pending
            .as_mut()
            .filter(|p| self.owner == Some(owner) && p.ticket == ticket && matches!(p.phase, Phase::Pending(_)))
            .ok_or(SaveError::Stale)
    }

    pub fn current(&mut self, owner: OwnerEpoch, generation: Generation) -> Result<&mut Pending<O>, SaveError> {
        let pending = self.find(owner, generation.ticket)?;
        if pending.phase != Phase::Pending(Some(generation)) {
            return Err(SaveError::Stale);
        }
        Ok(pending)
    }

    fn finish(&mut self, decision: Decision) -> O {
        let pending = self.pending.take().expect("checked pending review");
        match decision {
            Decision::Completed => self.decision_count += 1,
            Decision::Declined => {
                self.declined.insert(pending.proposal.digest);
                self.decision_count += 1;
            }
        }
        pending.origin
    }
}

/// Share one queue across windows. Keep private receipt routing in the origin.
pub struct Proposals<O = ()>(pub(super) Mutex<State<O>>);

impl<O> Default for Proposals<O> {
    fn default() -> Self {
        Self(Mutex::new(State::new(None)))
    }
}

/// The live guard can reserve a save once. Dropping it restores the review on failure.
pub(in crate::acp_profile) struct Reservation<'a, O: Clone> {
    queue: &'a Proposals<O>,
    decision: Option<Decision>,
    owner: OwnerEpoch,
    generation: Generation,
}

impl<O: Clone> Reservation<'_, O> {
    pub(in crate::acp_profile) fn completed(mut self) {
        self.decision = Some(Decision::Completed);
    }
}

impl<O: Clone> Drop for Reservation<'_, O> {
    fn drop(&mut self) {
        let mut state = self.queue.state();
        if state.owner != Some(self.owner) {
            return;
        }
        let Some(pending) = state
            .pending
            .as_mut()
            .filter(|p| p.phase == Phase::Saving(self.generation))
        else {
            return;
        };
        if let Some(decision) = self.decision.take() {
            state.finish(decision);
        } else {
            pending.start_review(self.generation);
        }
    }
}

impl<O: Clone> Proposals<O> {
    pub(super) fn state(&self) -> MutexGuard<'_, State<O>> {
        self.0.lock().expect("proposal queue poisoned")
    }

    fn try_state(&self) -> Result<MutexGuard<'_, State<O>>, SaveError> {
        self.0
            .try_lock()
            .map_err(|_| SaveError::Retryable("Profile review is busy. Try again."))
    }

    pub(super) fn reserve(&self, owner: OwnerEpoch, generation: Generation) -> Result<Reservation<'_, O>, SaveError> {
        let mut state = self.try_state()?;
        state.current(owner, generation)?.phase = Phase::Saving(generation);
        Ok(Reservation {
            queue: self,
            owner,
            generation,
            decision: None,
        })
    }

    pub fn set_owner(&self, owner: Option<OwnerEpoch>) -> Option<O> {
        let mut state = self.state();
        if state.owner == owner {
            return None;
        }
        std::mem::replace(&mut *state, State::new(owner))
            .pending
            .filter(|p| matches!(p.phase, Phase::Pending(_)))
            .map(|p| p.origin)
    }

    pub fn submit(&self, owner: OwnerEpoch, proposal: Proposal, origin: O) -> Result<Ticket, SubmitError> {
        let mut state = self.0.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => SubmitError::Busy,
            TryLockError::Poisoned(_) => SubmitError::Unavailable,
        })?;
        if state.owner != Some(owner) {
            return Err(SubmitError::Unavailable);
        }
        if state.declined.contains(&proposal.digest) {
            return Err(SubmitError::Declined);
        }
        if let Some(pending) = &state.pending {
            return Err(if pending.proposal.digest == proposal.digest {
                SubmitError::Duplicate
            } else {
                SubmitError::Conflict
            });
        }
        if state.decision_count >= MAX_DECISIONS_PER_EPOCH {
            return Err(SubmitError::Capacity);
        }

        let ticket = Ticket(Uuid::new_v4());
        state.pending = Some(Pending {
            ticket,
            origin,
            proposal,
            phase: Phase::Pending(None),
        });
        Ok(ticket)
    }

    pub fn pending(&self, owner: OwnerEpoch) -> Option<(Ticket, O)> {
        let state = self.state();
        let p = state
            .pending
            .as_ref()
            .filter(|p| state.owner == Some(owner) && matches!(p.phase, Phase::Pending(_)))?;
        Some((p.ticket, p.origin.clone()))
    }

    /// Include accepted saves until persistence finishes. Use pending for review actions.
    pub fn in_flight(&self, owner: OwnerEpoch) -> Option<(Ticket, O)> {
        let state = self.state();
        let p = state.pending.as_ref().filter(|_| state.owner == Some(owner))?;
        Some((p.ticket, p.origin.clone()))
    }

    pub fn discard_pending(&self, owner: OwnerEpoch, ticket: Ticket) -> Option<O> {
        let mut state = self.state();
        state.find(owner, ticket).ok()?;
        state.pending.take().map(|p| p.origin)
    }

    /// Record a decline for a pending ticket whose review could not be loaded.
    pub fn decline_unreviewable(&self, owner: OwnerEpoch, ticket: Ticket) -> Result<O, SaveError> {
        let mut state = self.try_state()?;
        state.find(owner, ticket)?;
        Ok(state.finish(Decision::Declined))
    }

    pub fn decline(&self, owner: OwnerEpoch, review: &ProposalReview) -> Result<O, SaveError> {
        self.reject(owner, review.generation)
    }

    pub(super) fn reject(&self, owner: OwnerEpoch, generation: Generation) -> Result<O, SaveError> {
        let mut state = self.try_state()?;
        state.current(owner, generation)?;
        Ok(state.finish(Decision::Declined))
    }

    pub fn review(&self, owner: OwnerEpoch, ticket: Ticket) -> Result<ProposalReview, SaveError> {
        self.resolve_review(self.reserve_review(owner, ticket)?)
    }

    /// Call only after validating the mount. This never waits for the queue.
    pub fn reserve_review(&self, owner: OwnerEpoch, ticket: Ticket) -> Result<ReviewReservation, SaveError> {
        let generation = Generation::new(ticket);
        self.try_state()?.find(owner, ticket)?.start_review(generation);
        Ok(ReviewReservation { owner, generation })
    }

    /// Release surface and live locks before resolving the executable.
    pub fn resolve_review(&self, reservation: ReviewReservation) -> Result<ProposalReview, SaveError> {
        self.lookup(reservation, resolve)
    }

    fn lookup(
        &self,
        reservation: ReviewReservation,
        resolve: impl FnOnce(&super::Profile) -> Result<super::Declaration, &'static str>,
    ) -> Result<ProposalReview, SaveError> {
        let ReviewReservation { owner, generation } = reservation;
        let (profile, submitted_json) = {
            let mut state = self.state();
            let proposal = &state.current(owner, generation)?.proposal;
            (proposal.profile.clone(), proposal.submitted_json.clone())
        };
        let preview = Preview {
            owner,
            name: profile.name().to_owned(),
            submitted_json,
            environment_names: profile.environment_names().to_vec(),
            requested_groups: profile.0.nexus_tools.groups.clone(),
            declaration: resolve(&profile),
            icon: super::super::IconPreview::load(profile.icon_path()),
        };
        self.state().current(owner, generation)?;
        Ok(ProposalReview { generation, preview })
    }
}

#[test]
fn replacement_during_lookup_invalidates_the_result() {
    use super::{LocalScope, validate};
    let owner = OwnerEpoch::new(
        LocalScope {
            installation: Uuid::new_v4(),
            user: Uuid::new_v4(),
        },
        Uuid::new_v4(),
    );
    let queue = Proposals::default();
    queue.set_owner(Some(owner));
    let proposal = || validate(&super::tests::request().to_string()).expect("valid");
    let ticket = queue.submit(owner, proposal(), 1).expect("submit");
    let result = queue.lookup(queue.reserve_review(owner, ticket).expect("reserve"), |_| {
        assert_eq!(queue.discard_pending(owner, ticket), Some(1));
        queue.submit(owner, proposal(), 2).expect("replace");
        Err("unresolved")
    });
    assert!(matches!(result, Err(SaveError::Stale)));
    assert_eq!(queue.discard_pending(owner, ticket), None);
    assert_eq!(queue.set_owner(None), Some(2));
}

#[test]
fn an_unloadable_decline_leaves_an_accepted_save_in_flight() {
    use super::{LocalScope, validate};
    let owner = OwnerEpoch::new(
        LocalScope {
            installation: Uuid::new_v4(),
            user: Uuid::new_v4(),
        },
        Uuid::new_v4(),
    );
    let queue = Proposals::default();
    queue.set_owner(Some(owner));
    let proposal = validate(&super::tests::request().to_string()).expect("valid proposal");
    let ticket = queue.submit(owner, proposal, 1).expect("submit");
    let reservation = queue.reserve_review(owner, ticket).expect("reserve");
    queue
        .state()
        .current(owner, reservation.generation)
        .expect("the reserved review is current")
        .phase = Phase::Saving(reservation.generation);
    assert_eq!(queue.decline_unreviewable(owner, ticket), Err(SaveError::Stale));
    assert_eq!(queue.in_flight(owner), Some((ticket, 1)));
}

#[test]
fn an_unloadable_decline_checks_the_owner_epoch_for_the_same_ticket() {
    use super::{LocalScope, validate};
    let scope = LocalScope {
        installation: Uuid::new_v4(),
        user: Uuid::new_v4(),
    };
    let previous = OwnerEpoch::new(scope, Uuid::new_v4());
    let current = OwnerEpoch::new(scope, Uuid::new_v4());
    let queue = Proposals::default();
    queue.set_owner(Some(current));
    let proposal = validate(&super::tests::request().to_string()).expect("valid proposal");
    let ticket = queue.submit(current, proposal, 1).expect("submit");
    assert_eq!(queue.decline_unreviewable(previous, ticket), Err(SaveError::Stale));
    assert_eq!(queue.decline_unreviewable(current, ticket), Ok(1));
}
