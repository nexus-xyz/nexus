//! The main window's frames read the detached Files registry and never sweep it. The registry's own timer retires a
//! revoked source, closes its window and draws the windows again, so the main window follows in its next frame.
use super::*;
use std::time::Duration;

fn frame(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn a_revoked_detached_files_window_closes_on_the_registry_timer_and_the_window_draws_again(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let source = SourceStore::new(&probe);
    let rpc = Rpc::default();
    let (workspace, _, cx) = setup(cx, &probe, &source, &rpc);
    let (owner, window, files) = detach(&workspace, cx);
    Store::open(&source.data.join("workbench.sqlite3"))
        .expect("original writer")
        .delete_thread(THREAD)
        .expect("real deletion");
    for _ in 0..3 {
        workspace.update(cx, |_, cx| cx.notify());
        frame(cx);
    }
    cx.cx.update(|cx| {
        assert!(!super::super::current(owner, cx), "every read skips the revoked owner");
        assert!(
            cx.global::<Registry>().id(owner).is_some(),
            "the main window's frames do not sweep the registry"
        );
    });
    let main = cx.update(|window, _| window.window_handle());
    let native = cx.cx.test_window(main);
    let wakes = native.frame_wake_count();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.cx
        .update(|cx| assert!(cx.global::<Registry>().id(owner).is_none(), "the timer retired it"));
    files.read_with(cx, |files, _| assert!(files.is_retired()));
    assert!(
        window.update(&mut cx.cx, |_, _, _| ()).is_err(),
        "the detached window closed"
    );
    assert!(
        native.frame_wake_count() > wakes,
        "nothing else announces the revoked source: the timer asks the main window for a frame"
    );
}

/// What the main window's frames cost while a Files window is detached. Ignored by default, like
/// `frame_cost_tests.rs`: run it with `--ignored --nocapture --test-threads=1` and compare before and after a change.
#[gpui_kit::test]
#[ignore = "a measurement, not a check"]
fn frame_cost_with_a_detached_files_window(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let source = SourceStore::new(&probe);
    let rpc = Rpc::default();
    let (workspace, _, cx) = setup(cx, &probe, &source, &rpc);
    detach(&workspace, cx);
    frame(cx);
    crate::measure::renders::reply_started();
    for _ in 0..200 {
        workspace.update(cx, |_, cx| cx.notify());
        frame(cx);
    }
    println!(
        "frame_cost 200 Workspace changes with a detached Files window: {}",
        crate::measure::renders::reply_summary()
    );
}

/// A parked Files owner (its window moved off the session) comes back on the next frame, with no sync and no notify:
/// the registry holds a returning owner, so `render` looks for it.
#[gpui_kit::test]
fn a_returning_files_owner_lands_in_the_window_on_its_next_frame(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let source = SourceStore::new(&probe);
    let rpc = Rpc::default();
    let (workspace, _, cx) = setup(cx, &probe, &source, &rpc);
    let (owner, window, _) = detach(&workspace, cx);
    window
        .update(&mut cx.cx, |_, window, _| window.remove_window())
        .expect("detached native close");
    cx.run_until_parked();
    frame(cx);
    let back = attached(&workspace, cx).expect("the closed window's Files came back");
    cx.cx.update(|cx| assert!(!super::super::returning(cx)));
    // Park it as moving off the session does, without notifying the Workspace or calling a sync.
    workspace.update(cx, |workspace, cx| {
        workspace.side.clear_files(true, cx);
        assert!(super::super::returning(cx), "the parked owner waits to come back");
        assert!(workspace.fixture_files().is_none());
    });
    frame(cx);
    let fresh = attached(&workspace, cx).expect("the next frame restored the returning owner");
    assert_ne!(fresh.entity_id(), back.entity_id());
    cx.cx.update(|cx| {
        assert!(!super::super::returning(cx));
        assert!(super::super::current(owner, cx));
    });
}
