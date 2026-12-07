//! What `Workspace::render` costs on frames where only a view inside it changed (`frame_cost_while_typing`), and on
//! frames where the Workspace itself changed (`frame_cost_when_the_workspace_changes`). Ignored by default: run them
//! with `cargo test -p nexus-desktop-gpui frame_cost -- --ignored --nocapture` and compare the lines before and after
//! a change. Timing in a debug build on a shared machine is rough; the synced count is exact.

use crate::workspace::{Auth, View, Workspace};
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};

/// A signed-in window on a chat, its composer focused.
fn window(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    window_on(cx, View::Chat)
}

/// A signed-in window on `view`, its composer focused.
fn window_on(cx: &mut TestAppContext, view: View) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _gateway_events) = crate::gateway::Gateway::start();
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            std::sync::Arc::new(gateway),
            events,
            arrivals,
            false,
            crate::workspace::machine_source::MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.auth = Auth::SignedIn;
        workspace.view = view;
        workspace.composer.text.update(cx, |text, cx| text.focus(window, cx));
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

#[gpui_kit::test]
#[ignore = "a measurement, not a check"]
fn frame_cost_while_typing(cx: &mut TestAppContext) {
    let (_workspace, cx) = window(cx);
    cx.simulate_input("h");
    cx.run_until_parked();
    crate::measure::renders::reply_started();
    for _ in 0..200 {
        cx.simulate_input("e");
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    println!(
        "frame_cost typing 200 characters: {}",
        crate::measure::renders::reply_summary()
    );
}

/// The same typing on New session, where the Workbench follows the home screen.
#[gpui_kit::test]
#[ignore = "a measurement, not a check"]
fn frame_cost_while_typing_on_new_session(cx: &mut TestAppContext) {
    let (_workspace, cx) = window_on(cx, View::NewCode);
    cx.simulate_input("h");
    cx.run_until_parked();
    crate::measure::renders::reply_started();
    for _ in 0..200 {
        cx.simulate_input("e");
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    println!(
        "frame_cost typing 200 characters on New session: {}",
        crate::measure::renders::reply_summary()
    );
}

/// Frames where the Workspace itself was notified, so `render` brings its derived state up to date on each.
#[gpui_kit::test]
#[ignore = "a measurement, not a check"]
fn frame_cost_when_the_workspace_changes(cx: &mut TestAppContext) {
    let (workspace, cx) = window(cx);
    crate::measure::renders::reply_started();
    for _ in 0..200 {
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    println!(
        "frame_cost 200 Workspace changes: {}",
        crate::measure::renders::reply_summary()
    );
}
