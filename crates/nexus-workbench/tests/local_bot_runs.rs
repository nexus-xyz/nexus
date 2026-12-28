//! A local bot run's session creation id: the workbench takes only a UUID (`creation_thread_id`), so a run whose id it
//! refused would fail before its session started.

use nexus_workbench::creation_thread_id;
use nexus_workbench::schedules::local_bots::run_request_id;

#[test]
fn a_local_bot_run_names_a_session_the_workbench_can_start() {
    let first = run_request_id("brun_01", 1);
    assert!(
        creation_thread_id(&first).is_ok(),
        "{first} is not a session creation id"
    );
    // The same run and attempt find the same session; a retry starts its own.
    assert_eq!(run_request_id("brun_01", 1), first);
    assert_ne!(run_request_id("brun_01", 2), first);
    assert_ne!(run_request_id("brun_02", 1), first);
}
