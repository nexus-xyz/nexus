//! The sign-ins a run acts under, as the person switches organization.

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;

use super::*;
use crate::event::Usage;
use crate::store::Store;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

/// A computer whose person switches between organizations: the sign-in now, and the ones kept for runs.
#[derive(Default)]
struct Switching {
    current: Mutex<Option<String>>,
    background: Mutex<Vec<(String, String)>>,
}

impl Host for Switching {
    fn signs_in_a_person(&self) -> bool {
        true
    }
    fn session_choice_identity(&self) -> Option<String> {
        self.current.lock().expect("sign-in").clone()
    }
    fn kept_sign_ins(&self) -> Option<&dyn KeptSignIns> {
        Some(self)
    }
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
        Box::pin(async { Err("no process".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn emit(&self, _: Emit) {}
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
}

impl KeptSignIns for Switching {
    fn background_sign_ins(&self) -> Vec<(String, String)> {
        self.background.lock().expect("kept").clone()
    }
}

/// Ada, signed in to `gw|a` as `a1`.
fn bench() -> (Arc<Switching>, Workbench) {
    let store = Store::in_memory().expect("a store");
    for identity in ["a1", "b1"] {
        store.set_sign_in_person(identity, Some("Ada")).expect("named");
    }
    store.set_sign_in_person("c1", Some("Bea")).expect("named");
    let host = Arc::new(Switching::default());
    *host.current.lock().expect("sign-in") = Some("a1".into());
    let config = Config {
        scope: "gw|a".into(),
        shell: crate::process::Shell::sh(),
        ..Config::default()
    };
    let wb = Workbench::new(store, host.clone(), config).expect("a workbench");
    (host, wb)
}

/// Ada switches to `gw|b`, and the host keeps her sign-in to `gw|a` for its runs.
fn switch_keeping(host: &Switching, wb: &Workbench) {
    *host.background.lock().expect("kept") = vec![("gw|a".into(), "a1".into())];
    *host.current.lock().expect("sign-in") = Some("b1".into());
    wb.set_scope("gw|b");
}

#[test]
fn a_sign_in_kept_after_a_switch_still_holds_in_its_organization() {
    let (host, wb) = bench();
    switch_keeping(&host, &wb);
    assert!(holds_sign_in(&wb, "gw|a", Some("a1")));
    assert!(holds_sign_in(&wb, "gw|b", Some("b1")));
    assert!(!holds_sign_in(&wb, "gw|b", Some("a1")));
    assert_eq!(identity_for_scope(&wb, "gw|a").as_deref(), Some("a1"));
}

#[test]
fn a_sign_in_dropped_by_the_host_no_longer_holds() {
    let (host, wb) = bench();
    switch_keeping(&host, &wb);
    // A sign-out, or someone else's sign-in: the host keeps nothing.
    host.background.lock().expect("kept").clear();
    *host.current.lock().expect("sign-in") = Some("c1".into());
    wb.set_scope("gw|b");
    assert!(!holds_sign_in(&wb, "gw|a", Some("a1")));
    assert!(!holds_scope(&wb, "gw|a"));
}

/// An agent that says nothing.
struct Silent;
impl crate::driver::Protocol for Silent {
    fn open(&mut self) -> Vec<crate::driver::Out> {
        vec![]
    }
    fn say_with_seq(&mut self, _: crate::driver::Say, _: Option<i64>) -> Vec<crate::driver::Out> {
        vec![]
    }
    fn read(&mut self, _: &str) -> Vec<crate::driver::Out> {
        vec![]
    }
}

/// A run of session `id` in `scope`, its session in `status`.
fn run(wb: &Workbench, id: &str, scope: &str, status: crate::event::ThreadStatus) {
    let mut record = crate::store::test_record(id, scope);
    record.summary.status = status;
    wb.store().insert_thread(&record).expect("a session");
    let (live, _input) = crate::test_live::live_in(Box::new(Silent), scope);
    wb.inner.live.lock().expect("runs").insert(id.into(), live);
}

/// The crew tools of a run of `gw|a` keep answering it after the switch, and stop once its sign-in goes.
#[test]
fn a_run_of_the_organization_left_keeps_its_crew_tools_while_its_sign_in_is_kept() {
    let (host, wb) = bench();
    let (live, _input) = crate::test_live::live_in(Box::new(Silent), "gw|a");
    wb.inner.live.lock().expect("runs").insert("run-a".into(), live);
    switch_keeping(&host, &wb);
    assert!(caller_signed_in(&wb, "run-a", Some("a1")));
    assert!(!caller_signed_in(&wb, "run-b", Some("a1")), "no run of its own");
    host.background.lock().expect("kept").clear();
    assert!(!caller_signed_in(&wb, "run-a", Some("a1")));
}

/// The "1 running" beside the organization left: its agent at work counts, and the one that waits for a message does not.
#[test]
fn the_organization_left_counts_its_agents_at_work() {
    use crate::event::ThreadStatus;
    let (host, wb) = bench();
    run(&wb, "works", "gw|a", ThreadStatus::Running);
    run(&wb, "asks", "gw|a", ThreadStatus::Approval);
    run(&wb, "waits", "gw|a", ThreadStatus::Idle);
    switch_keeping(&host, &wb);
    assert_eq!(live_runs_by_scope(&wb), BTreeMap::from([("gw|a".to_owned(), 2)]));
}

/// Another person signs in: the agents of the one before count nowhere, also while they stop.
#[test]
fn another_persons_sign_in_counts_no_agent_of_the_one_before() {
    let (host, wb) = bench();
    run(&wb, "works", "gw|a", crate::event::ThreadStatus::Running);
    switch_keeping(&host, &wb);
    host.background.lock().expect("kept").clear();
    *host.current.lock().expect("sign-in") = Some("c1".into());
    wb.set_scope("gw|b");
    assert_eq!(live_runs_by_scope(&wb), BTreeMap::new());
}

#[test]
fn a_session_of_the_organization_left_is_its_runs_while_the_sign_in_is_kept() {
    let (host, wb) = bench();
    let adas = SessionOwner::new("gw|a", Maker::Person("Ada".into()));
    let beas = SessionOwner::new("gw|a", Maker::Person("Bea".into()));
    switch_keeping(&host, &wb);
    assert!(!wb.in_scope(&adas), "the person sees the organization shown only");
    assert!(in_run_scope(&wb, &adas));
    assert!(!in_run_scope(&wb, &beas));
    host.background.lock().expect("kept").clear();
    assert!(!in_run_scope(&wb, &adas));
}
