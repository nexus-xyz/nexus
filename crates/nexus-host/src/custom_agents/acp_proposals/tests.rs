use std::{
    path::PathBuf,
    sync::{
        RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use nexus_desktop_core::local_acp::{Registry as Folder, person_id};
use nexus_workbench::acp_profile::setup::validate;

use super::{queue::fixture_run, *};

#[test]
fn unsupported_platform_precedes_service_mode() {
    assert_eq!(startup_blocker(false, false, true), Some(Unavailable::Platform));
}

#[test]
fn flag_off_precedes_service_mode_on_linux() {
    assert_eq!(startup_blocker(true, false, true), Some(Unavailable::FlagOff));
}

#[test]
fn service_mode_blocks_setup_even_with_the_flag_on() {
    assert_eq!(startup_blocker(true, true, true), Some(Unavailable::ServiceMode));
    assert_eq!(startup_blocker(true, true, false), None);
}

fn proposal(name: &str) -> Proposal {
    #[cfg(not(windows))]
    let command = "/opt/example/acp";
    #[cfg(windows)]
    let command = r"C:\Example\acp.exe";
    validate(&serde_json::json!({"version":1,"name":name,"protocol":"acp","command":command}).to_string())
        .expect("portable proposal")
}

type Composer = Arc<Mutex<Option<String>>>;

/// An account that stays current until the next read of it.
struct FakeAccess {
    read: Arc<AtomicU64>,
    at: u64,
    composer: Composer,
}

impl Access for FakeAccess {
    fn current(&self) -> bool {
        self.read.load(Ordering::SeqCst) == self.at
    }

    fn renew(&mut self, next: &Self) -> bool {
        self.current() && next.current()
    }

    fn with_composer_authority<T>(&self, _: &str, action: impl FnOnce(&str) -> T) -> Option<T> {
        self.composer.lock().unwrap().as_deref().map(action)
    }
}

struct Fixture {
    adapter: Arc<Adapter<FakeAccess>>,
    read: Arc<AtomicU64>,
    installation: Uuid,
    composer: Composer,
    receiver: mpsc::Receiver<()>,
}

impl Fixture {
    fn new() -> Self {
        let adapter = Arc::new(Adapter::new(Setup {
            data: PathBuf::new(),
            registry: Folder::at(None),
            allowed: Arc::new(|| true),
            account_switch: Box::leak(Box::new(RwLock::new(()))),
        }));
        let (_, receiver) = adapter.mount().unwrap();
        let fixture = Self {
            adapter,
            read: Arc::new(AtomicU64::new(1)),
            installation: Uuid::new_v4(),
            composer: Composer::default(),
            receiver,
        };
        fixture.account("a");
        fixture
    }

    fn account(&self, name: &str) {
        let _epoch = self.adapter.set_account(
            Some(AccountBinding {
                scope: format!("https://gateway.invalid|{name}"),
                user: person_id(name),
                organization: name.into(),
                access: FakeAccess {
                    read: self.read.clone(),
                    at: self.read.load(Ordering::SeqCst),
                    composer: self.composer.clone(),
                },
                installation: Some(self.installation),
            }),
            || {},
        );
    }

    fn composer_is(&self, id: Option<&str>) {
        *self.composer.lock().unwrap() = id.map(str::to_owned);
    }

    fn authority(&self) -> Authority {
        self.adapter.authority().expect("ready authority")
    }

    fn submit(&self, run: Arc<Run>, proposal: Proposal) -> Outcome {
        let authority = self.authority();
        let outcome =
            self.adapter
                .control
                .lock()
                .unwrap()
                .receipts
                .submit(&self.adapter.proposals, &authority, run, proposal);
        let signal = self
            .adapter
            .control
            .lock()
            .unwrap()
            .surface
            .as_ref()
            .unwrap()
            .signal
            .clone();
        notify_pending(outcome.expect("a queue that nobody else holds"), &signal)
    }

    fn surface(&self) -> Uuid {
        self.adapter.control.lock().unwrap().surface.as_ref().unwrap().id
    }

    fn review(&self) -> ProposalReview {
        let authority = self.authority();
        let (ticket, _) = self.adapter.live_pending(&authority).unwrap();
        self.adapter.resolve_review(&authority, self.surface(), ticket).unwrap()
    }

    fn decline(&self, surface: Uuid, review: &ProposalReview) -> Result<(), &'static str> {
        let authority = self.authority();
        self.adapter.decline(&authority, surface, review.ticket(), || {
            self.adapter.proposals.decline(owner_epoch(&authority), review)
        })
    }

    fn receipt_count(&self) -> usize {
        self.adapter.control.lock().unwrap().receipts.len()
    }

    fn status(&self, run: &Run) -> Outcome {
        self.adapter.status_for(&self.authority(), &run.origin)
    }
}

#[test]
fn remount_preserves_draft_decisions_and_private_receipts_but_invalidates_clicks() {
    let mut f = Fixture::new();
    let original = f.authority();
    let first = fixture_run("first", "run", |_| true);
    let next = fixture_run("first", "next", |_| true);
    let other = fixture_run("other", "run", |_| true);
    assert!(matches!(f.submit(first.clone(), proposal("First")), Outcome::Pending));
    f.decline(f.surface(), &f.review()).unwrap();
    assert!(matches!(f.submit(next.clone(), proposal("Next")), Outcome::Pending));
    let old = f.surface();
    let review = f.review();
    f.adapter.unmount(old);
    assert_eq!(f.adapter.authority().err(), Some(Unavailable::ReviewSurface));
    let (fresh, rx) = f.adapter.mount().unwrap();
    f.receiver = rx;
    f.receiver.try_recv().expect("remount wakes the new surface");
    f.adapter.unmount(old);
    assert!(f.authority().same_epoch(&original));
    assert!(f.decline(old, &review).is_err());
    assert!(matches!(f.status(&first), Outcome::Declined));
    assert!(matches!(f.status(&next), Outcome::Pending));
    assert!(matches!(f.status(&other), Outcome::Unavailable));
    let replacement = f.review();
    assert_eq!(replacement.ticket(), review.ticket());
    assert!(f.adapter.resolve_review(&original, old, review.ticket()).is_err());
    assert!(f.decline(fresh, &review).is_err());
    f.decline(fresh, &replacement).unwrap();
    assert!(matches!(f.submit(other.clone(), proposal("First")), Outcome::Conflict));
    assert!(matches!(f.status(&other), Outcome::Unavailable));
    f.account("b");
    f.account("a");
    assert!(!original.same_epoch(&f.authority()));
    assert!(matches!(f.status(&first), Outcome::Unavailable));
    assert!(matches!(f.submit(other, proposal("First")), Outcome::Pending));
}

#[test]
fn an_ended_run_cannot_discard_a_replacement() {
    let f = Fixture::new();
    let ended = Arc::new(AtomicBool::new(false));
    let run = {
        let ended = ended.clone();
        let adapter = Arc::downgrade(&f.adapter);
        fixture_run("session", "old", move |_| {
            let adapter = adapter.upgrade().unwrap();
            assert!(adapter.control.try_lock().is_ok());
            !ended.load(Ordering::SeqCst)
        })
    };
    f.submit(run, proposal("Draft"));
    let review = f.review();
    ended.store(true, Ordering::SeqCst);
    assert!(f.decline(f.surface(), &review).is_err());
    let next = fixture_run("session", "new", |_| true);
    assert!(matches!(f.submit(next.clone(), proposal("Draft")), Outcome::Pending));
    assert!(
        f.adapter
            .proposals
            .discard_pending(owner_epoch(&f.authority()), review.ticket())
            .is_none()
    );
    assert!(matches!(f.status(&next), Outcome::Pending));
}

#[test]
fn current_auth_and_a_live_review_receiver_are_required() {
    let mut f = Fixture::new();
    let authority = f.authority();
    f.account("a");
    assert!(f.authority().same_epoch(&authority));
    f.read.fetch_add(1, Ordering::SeqCst);
    assert_eq!(f.adapter.authority().err(), Some(Unavailable::Account));
    f.account("a");
    assert!(!f.authority().same_epoch(&authority));
    f.receiver.close();
    assert_eq!(f.adapter.authority().err(), Some(Unavailable::ReviewSurface));
    f.read.fetch_add(1, Ordering::SeqCst);
    assert_eq!(f.adapter.authority().err(), Some(Unavailable::Account));
}

#[test]
fn every_origin_keeps_its_receipt_through_the_last_decision() {
    let mut f = Fixture::new();
    let run = |number: usize| fixture_run("lead", &number.to_string(), |_| true);
    for number in 0..64 {
        assert!(matches!(
            f.submit(run(number), proposal(&format!("Draft {number}"))),
            Outcome::Pending
        ));
        f.receiver.try_recv().unwrap();
        f.decline(f.surface(), &f.review()).unwrap();
    }
    for number in 0..64 {
        assert!(matches!(f.status(&run(number)), Outcome::Declined));
    }
    assert!(matches!(f.submit(run(64), proposal("Draft 0")), Outcome::Conflict));
    assert!(matches!(f.submit(run(64), proposal("Later")), Outcome::Unavailable));
    assert!(f.receiver.try_recv().is_err());
    assert!(matches!(f.status(&run(64)), Outcome::Unavailable));
    assert!(matches!(f.status(&run(0)), Outcome::Declined));
    assert_eq!(f.receipt_count(), 64);
    f.account("b");
    assert_eq!(f.receipt_count(), 0);
    f.account("a");
    assert!(matches!(f.status(&run(0)), Outcome::Unavailable));
}

#[test]
fn discarded_runs_leave_only_the_decided_receipt() {
    let f = Fixture::new();
    let first = fixture_run("lead", "first", |_| true);
    f.submit(first.clone(), proposal("First"));
    f.decline(f.surface(), &f.review()).unwrap();
    for number in 0..128 {
        let ended = fixture_run("lead", &number.to_string(), |_| false);
        assert!(matches!(
            f.submit(ended.clone(), proposal("Discarded")),
            Outcome::Pending
        ));
        assert_eq!(f.receipt_count(), 2);
        assert!(f.adapter.live_pending(&f.authority()).is_err());
        assert_eq!(f.receipt_count(), 1);
        assert!(matches!(f.status(&ended), Outcome::Unavailable));
        assert!(matches!(f.status(&first), Outcome::Declined));
    }
}

#[test]
fn status_stays_pending_between_queue_completion_and_recording() {
    let f = Fixture::new();
    let run = fixture_run("lead", "same", |_| true);
    assert!(matches!(f.submit(run.clone(), proposal("First")), Outcome::Pending));
    let owner = owner_epoch(&f.authority());
    let completed = f.adapter.proposals.decline(owner, &f.review()).unwrap();
    assert!(f.adapter.proposals.in_flight(owner).is_none());
    assert!(matches!(f.status(&run), Outcome::Pending));

    completed.record(Outcome::Declined);
    assert!(matches!(f.status(&run), Outcome::Declined));
    let retry = fixture_run("lead", "same", |_| true);
    assert!(matches!(f.submit(retry, proposal("First")), Outcome::Conflict));
    assert!(matches!(f.status(&run), Outcome::Declined));
}

#[test]
fn a_late_discard_or_completion_cannot_replace_the_same_origins_new_receipt() {
    let f = Fixture::new();
    let old = fixture_run("lead", "same", |_| false);
    f.submit(old.clone(), proposal("First"));
    assert!(f.adapter.live_pending(&f.authority()).is_err());
    let current = fixture_run("lead", "same", |_| true);
    f.submit(current.clone(), proposal("Second"));
    old.record(Outcome::Applied);
    f.adapter.control.lock().unwrap().receipts.discard(&old);
    f.decline(f.surface(), &f.review()).unwrap();
    assert_eq!(f.receipt_count(), 1);
    assert!(matches!(f.status(&current), Outcome::Declined));
    let next = fixture_run("lead", "same", |_| true);
    assert!(matches!(f.submit(next.clone(), proposal("Third")), Outcome::Pending));
    assert_eq!(f.receipt_count(), 1);
    assert!(matches!(f.status(&next), Outcome::Pending));
}

#[test]
fn a_message_box_that_left_refuses_a_new_proposal_but_not_an_existing_review() {
    let mut fixture = Fixture::new();
    fixture.composer_is(Some("box"));
    let admitted = fixture.authority();
    assert_eq!(admitted.composer_authority.as_deref(), Some("box"));

    let run = fixture_run("lead", "run", |_| true);
    let refused = fixture_run("lead", "other", |_| true);
    assert!(
        fixture
            .adapter
            .enqueue(&admitted, "another box", refused, &Ok(proposal("Draft")))
            .is_err()
    );
    let (outcome, signal) = fixture
        .adapter
        .enqueue(&admitted, "box", run.clone(), &Ok(proposal("Draft")))
        .unwrap();
    assert!(matches!(notify_pending(outcome, &signal), Outcome::Pending));
    fixture
        .receiver
        .try_recv()
        .expect("the holder receives its pending proposal");
    let review = fixture.review();
    fixture.composer_is(None);
    let after = fixture.authority();
    assert!(after.composer_authority.is_none());
    assert!(after.same_epoch(&admitted));
    let late = fixture_run("lead", "late", |_| true);
    assert!(
        fixture
            .adapter
            .enqueue(&admitted, "box", late, &Ok(proposal("Late")))
            .is_err()
    );
    fixture.decline(fixture.surface(), &review).unwrap();
    assert!(matches!(fixture.status(&run), Outcome::Declined));
}

#[cfg(unix)]
#[path = "save_tests.rs"]
mod saves;

#[test]
fn busy_control_refuses_acceptance_before_running_the_decision() {
    let f = Fixture::new();
    let authority = f.authority();
    let surface = f.surface();
    let run = fixture_run("session", "run", |_| true);
    let _held = f.adapter.control.lock().unwrap();
    let result: Result<(), SaveError> = f
        .adapter
        .accept(&authority, surface, &run, || panic!("busy control accepted a decision"));
    assert!(matches!(result, Err(SaveError::Retryable(_))));
}

#[test]
fn an_unloadable_decline_only_removes_its_ticket_and_records_the_decision() {
    let f = Fixture::new();
    let surface = f.surface();
    assert!(
        f.adapter.surface_authority(surface).is_err(),
        "the fixture has no registered installation"
    );
    let first = fixture_run("first", "run", |_| true);
    assert!(matches!(f.submit(first, proposal("First")), Outcome::Pending));
    let (_, stale) = f.adapter.pending_decline(surface).unwrap().unwrap();
    f.decline(surface, &f.review()).unwrap();

    let second = fixture_run("second", "run", |_| true);
    assert!(matches!(f.submit(second.clone(), proposal("Second")), Outcome::Pending));
    assert_eq!(f.adapter.decline_pending(surface, stale), Err(STALE));
    assert!(matches!(f.status(&second), Outcome::Pending));

    let (_, current) = f.adapter.pending_decline(surface).unwrap().unwrap();
    f.adapter.decline_pending(surface, current).unwrap();
    assert!(f.adapter.pending_decline(surface).unwrap().is_none());
    assert!(matches!(f.status(&second), Outcome::Declined));
    assert!(matches!(f.submit(second, proposal("Second")), Outcome::Conflict));
}
