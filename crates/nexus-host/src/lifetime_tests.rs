//! When the service stops by itself, on tokio's paused clock: a day passes at once.

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
use nexus_workbench::lease::{Claim, Work};
use nexus_workbench::schedules::{ScheduleInput, ScheduleView, When};
use tokio::sync::watch;
use tokio::time::Instant;

use super::*;
use crate::own_account::{self, Org, Saved, Source};
use crate::server::SignInBody;
use crate::server::tests::local_service;

const IDLE_EXIT: Duration = Duration::from_secs(15 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

thread_local! {
    /// "Keep agents running" in this test. Each test runs on its own thread, and the service's loop with it.
    static SWITCH: Cell<bool> = const { Cell::new(true) };
}

fn service(switch: bool) -> Arc<Server> {
    SWITCH.set(switch);
    set_keep_running(Arc::new(|| SWITCH.get()));
    Arc::new(local_service(false))
}

/// How long until the service stops by itself. None: it still runs after a day.
async fn stops_after(server: &Arc<Server>) -> Option<Duration> {
    let (quit, mut stopped) = watch::channel(false);
    let started = Instant::now();
    let idle = nexus_task::spawn(crate::local::exit_when_idle(server.clone(), IDLE_EXIT, quit));
    let stopped = tokio::time::timeout(DAY, stopped.wait_for(|stopped| *stopped)).await;
    idle.abort();
    stopped.is_ok().then(|| started.elapsed())
}

/// Work that holds the lease until the flag is cleared.
fn hold(server: &Server, work: Work) -> Arc<AtomicBool> {
    let held = Arc::new(AtomicBool::new(true));
    server.api.workbench().add_lease_source(Box::new({
        let held = held.clone();
        move || held.load(Ordering::SeqCst).then(|| Claim::new("t", work))
    }));
    held
}

fn schedule(server: &Server, project: &std::path::Path, when: When) -> (ScheduleView, ScheduleInput) {
    let workbench = server.api.workbench();
    let project = workbench.add_project(project).expect("project");
    let input = ScheduleInput {
        project_id: project.id,
        title: None,
        prompt: "Triage the new issues".into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::AcceptEdits,
        effort: None,
        via: Via::Nexus,
        worktree: false,
        repo: None,
        when,
        enabled: true,
        max_runs_per_day: None,
        catch_up: true,
        overlap: Default::default(),
        timeout_minutes: None,
    };
    let saved = workbench.save_schedule(None, input.clone(), None).expect("schedule");
    (saved, input)
}

#[tokio::test(start_paused = true)]
async fn left_alone_it_stops_after_its_idle_time_or_soon_with_the_switch_off() {
    assert_eq!(stops_after(&service(true)).await, Some(IDLE_EXIT));
    assert_eq!(stops_after(&service(false)).await, Some(LEFT_ALONE));
}

#[tokio::test(start_paused = true)]
async fn a_connected_client_keeps_it_and_the_wait_counts_from_the_last_one() {
    for (switch, wait) in [(true, IDLE_EXIT), (false, LEFT_ALONE)] {
        let server = service(switch);
        let (first, second) = (server.hub.subscribe(), server.hub.subscribe());
        assert_eq!(stops_after(&server).await, None, "two clients, switch {switch}");
        drop(first);
        assert_eq!(stops_after(&server).await, None, "one client, switch {switch}");
        drop(second);
        assert_eq!(stops_after(&server).await, Some(wait));
    }
}

/// The switch never decides about work that runs or waits for the person: `nexus_workbench::lease` lists it.
#[tokio::test(start_paused = true)]
async fn it_never_stops_while_work_holds_the_lease() {
    for (switch, wait) in [(true, IDLE_EXIT), (false, LEFT_ALONE)] {
        for work in [
            Work::Turn,
            Work::Approval,
            Work::Starting,
            Work::Command,
            Work::Subagent,
        ] {
            let server = service(switch);
            let held = hold(&server, work);
            assert_eq!(stops_after(&server).await, None, "{work:?}, switch {switch}");
            held.store(false, Ordering::SeqCst);
            assert_eq!(stops_after(&server).await, Some(wait), "{work:?} done, switch {switch}");
        }
    }
}

/// A message that arrives between the last look and the stop: the stop is refused, and the service stays.
#[tokio::test(start_paused = true)]
async fn work_that_arrives_at_the_last_moment_stops_the_stop() {
    let server = service(true);
    let asked: Mutex<Option<Instant>> = Mutex::new(None);
    let arrived = AtomicBool::new(false);
    // Only the look that is about to stop the service asks twice at one time: free, then taken.
    server.api.workbench().add_lease_source(Box::new(move || {
        let now = Instant::now();
        let again = asked.lock().expect("asked").replace(now) == Some(now);
        (again && !arrived.swap(true, Ordering::SeqCst)).then(|| Claim::new("t", Work::Starting))
    }));
    let stopped = stops_after(&server).await.expect("it stops once the work is done");
    assert!(stopped > IDLE_EXIT, "stopped over the new work, after {stopped:?}");
}

#[tokio::test(start_paused = true)]
async fn with_the_switch_on_a_schedule_keeps_it_up_until_it_is_off() {
    let project = tempfile::tempdir().expect("project");
    let server = service(true);
    let (saved, mut input) = schedule(&server, project.path(), When::Interval { minutes: 60 });
    assert_eq!(stops_after(&server).await, None);

    input.enabled = false;
    let workbench = server.api.workbench();
    workbench
        .save_schedule(Some(&saved.schedule.id), input, None)
        .expect("turned off");
    assert_eq!(stops_after(&server).await, Some(IDLE_EXIT));
}

#[tokio::test(start_paused = true)]
async fn a_schedule_does_not_keep_it_up_with_the_switch_off_or_with_no_time() {
    let project = tempfile::tempdir().expect("project");
    let server = service(false);
    schedule(&server, project.path(), When::Interval { minutes: 60 });
    assert_eq!(stops_after(&server).await, Some(LEFT_ALONE));

    let server = service(true);
    schedule(&server, project.path(), When::Manual);
    assert_eq!(stops_after(&server).await, Some(IDLE_EXIT));
}

/// Session sync and today's Remote control reach this computer through the service: the switch off does not cut them
/// sooner than before.
#[tokio::test(start_paused = true)]
async fn with_sync_on_it_keeps_the_longer_wait() {
    let server = service(false);
    let sync = server.local.as_ref().expect("the app's service").local_sync();
    let device = nexus_client::e2e::DeviceKey::generate();
    sync.set_device(Some(&nexus_client::e2e::b64u(&device.secret_bytes()[..])));
    assert!(sync.on());
    assert_eq!(stops_after(&server).await, Some(IDLE_EXIT));
    sync.set_device(None);
    assert_eq!(stops_after(&server).await, Some(LEFT_ALONE));
}

/// What the app saved, for a Gateway nothing answers at.
struct Offline;

impl Source for Offline {
    fn saved(&self) -> Option<Saved> {
        Some(Saved {
            gateway: "http://127.0.0.1:1".into(),
            token: "nxc_saved".to_string().into(),
        })
    }

    fn sign_in(&self, _: &Saved, _: &Org) -> Option<SignInBody> {
        None
    }
}

fn nothing_remembered() -> own_account::Memory {
    let folder = tempfile::tempdir().expect("folder");
    own_account::Memory::at(folder.path().join("gone").join("own-org.json"))
}

/// It knows its schedules only once it is signed in. An app's sign-in ends its own tries.
#[tokio::test(start_paused = true)]
async fn started_offline_it_stays_up_while_its_own_sign_in_tries() {
    let server = service(true);
    let signs_in = nexus_task::spawn(own_account::sign_in(
        server.clone(),
        Arc::new(Offline),
        nothing_remembered(),
    ));
    assert_eq!(stops_after(&server).await, None);

    let app = serde_json::from_value(serde_json::json!({
        "gateway": "http://127.0.0.1:1", "token": "nxc_the_apps", "scope": "http://127.0.0.1:1|acme",
    }));
    server.sign_in(&app.expect("a sign-in")).expect("the app's");
    signs_in.await.expect("its own sign-in ends");
    assert_eq!(stops_after(&server).await, Some(IDLE_EXIT));
}

#[tokio::test(start_paused = true)]
async fn started_offline_with_the_switch_off_it_still_stops_soon() {
    let server = service(false);
    let signs_in = nexus_task::spawn(own_account::sign_in(
        server.clone(),
        Arc::new(Offline),
        nothing_remembered(),
    ));
    assert_eq!(stops_after(&server).await, Some(LEFT_ALONE));
    signs_in.abort();
}
