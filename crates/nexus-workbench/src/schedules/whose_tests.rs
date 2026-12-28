//! Whose a schedule is, where the person changes in the middle of a step.

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use serde_json::json;

use super::*;
use crate::event::Usage;
use crate::store::Store;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

/// A computer that one person after another signs in to.
struct SignedIn(Mutex<&'static str>);

impl Host for SignedIn {
    fn signs_in_a_person(&self) -> bool {
        true
    }
    fn session_choice_identity(&self) -> Option<String> {
        Some((*self.0.lock().expect("sign-in")).into())
    }
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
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

/// The app with a schedule of Ada's, who is signed in.
struct Bench {
    host: Arc<SignedIn>,
    wb: Workbench,
    id: String,
    _folder: tempfile::TempDir,
}

fn bench() -> Bench {
    let folder = tempfile::tempdir().expect("a folder");
    let store = Store::in_memory().expect("a store");
    for (identity, person) in [("a1", "Ada"), ("b1", "Bea")] {
        store.set_sign_in_person(identity, Some(person)).expect("named");
    }
    let host = Arc::new(SignedIn(Mutex::new("a1")));
    let config = Config {
        scope: "gw|acme".into(),
        shell: crate::process::Shell::sh(),
        ..Config::default()
    };
    let wb = Workbench::new(store, host.clone(), config).expect("a workbench");
    let project = wb.add_project(folder.path()).expect("a project").id;
    let input: ScheduleInput = serde_json::from_value(json!({
        "projectId": project, "title": "Triage", "prompt": "Triage the new issues", "agent": "claude", "model": null,
        "permissionMode": "plan", "effort": null, "via": "nexus", "worktree": false,
        "when": {"kind": "interval", "minutes": 60}, "enabled": true, "maxRunsPerDay": null, "catchUp": true
    }))
    .expect("an input");
    let id = wb.save_schedule(None, input, None).expect("saved").schedule.id;
    Bench {
        host,
        wb,
        id,
        _folder: folder,
    }
}

impl Bench {
    fn signs_in(&self, identity: &'static str) {
        *self.host.0.lock().expect("sign-in") = identity;
    }
}

/// Ada signs out and Bea signs in after Nexus took the run and before its session starts.
#[tokio::test]
async fn a_run_starts_only_on_the_account_that_it_was_taken_on() {
    let bench = bench();
    let (schedule, account) = bench.wb.claim_run(&bench.id, false).expect("taken");
    bench.signs_in("b1");
    let start = bench
        .wb
        .start_run(schedule, &account, Trigger::Now, uuid::Uuid::new_v4().to_string(), None);
    let refused = start.await.expect_err("refused");
    assert_eq!(refused, "The account changed before the session could start.");
    assert!(bench.wb.store().threads("gw|acme").expect("reads").is_empty());
}

/// The undo of a delete is for the schedule's person, and the schedule is theirs again.
#[test]
fn only_its_person_puts_a_deleted_schedule_back() {
    let bench = bench();
    let (owner, schedule) = bench.wb.owned_schedule(&bench.id).expect("Ada's");
    bench.wb.delete_schedule(&bench.id).expect("deleted");
    bench.wb.restore_schedule(&owner, schedule).expect("back");
    assert_eq!(bench.wb.owned_schedule(&bench.id).expect("Ada's").0, owner);
    bench.signs_in("b1");
    assert!(bench.wb.owned_schedule(&bench.id).is_err());
}
