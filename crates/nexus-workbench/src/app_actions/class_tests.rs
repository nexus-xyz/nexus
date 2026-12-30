//! Each action's class, and the store actions Gateway's relay needs: `session.stop` and `session.mark_read`.

use serde_json::json;

use super::{bench, record};
use crate::app_actions::{CATALOG, Class, acp_setup, action, mcp};
use crate::event::ThreadStatus;
use crate::linked::OrchCode;

/// Exactly these need the person's Desktop. Gateway's relay sends any other action to the engine with no window.
#[test]
fn only_the_window_and_desktop_review_actions_are_window_class() {
    let mut window: Vec<&str> = CATALOG
        .iter()
        .filter(|action| action.class() == Class::Window)
        .map(|action| action.id)
        .collect();
    window.sort_unstable();
    let mut expected = vec![
        acp_setup::HELP,
        acp_setup::PROPOSE,
        acp_setup::STATUS,
        acp_setup::REVOKE_PROFILE,
        mcp::ADD,
        mcp::STATUS,
        "window.read",
        "setting.get",
        "setting.set",
        "project.create",
        "project.link_folder",
        "project.unlink_folder",
        "project.fold",
        "session.open",
        "settings.open",
        "schedule.open",
        "side_pane.toggle",
        "layout.theme",
        "interface.read",
        "interface.propose",
        "interface.undo",
    ];
    expected.sort_unstable();
    assert_eq!(window, expected);
    for action in CATALOG {
        assert_eq!(action.describe()["class"], action.class().label(), "{}", action.id);
    }
}

#[test]
fn stop_ends_only_the_turns_that_run_and_keeps_no_undo() {
    let bench = bench();
    let mut running = record("r", &bench.project.id, "Busy");
    running.summary.status = ThreadStatus::Running;
    bench.workbench.store().insert_thread(&running).expect("saved");
    let outcome = bench
        .run("session.stop", json!({"session_ids": ["r", "a"]}))
        .expect("stopped");
    assert_eq!(outcome.result, json!({"stopped": ["r"], "not_running": ["a"]}));
    assert!(outcome.undo.is_empty(), "nothing puts a turn back");
    assert!(
        bench.workbench.record("r").expect("a session").halt.is_some(),
        "halted as the person's Stop"
    );
    assert!(
        bench.workbench.record("a").expect("a session").halt.is_none(),
        "an idle one is left alone"
    );
}

#[test]
fn mark_read_is_unsupported_because_the_engine_keeps_no_unread_marks() {
    let bench = bench();
    let refused = bench
        .run("session.mark_read", json!({"session_ids": ["a"]}))
        .expect_err("refused");
    assert_eq!(refused.code, OrchCode::Unsupported);
    assert!(refused.message.contains("each Nexus app"), "{}", refused.message);
    assert_eq!(
        action("session.mark_read").map(|action| action.class()),
        Some(Class::State)
    );
}
