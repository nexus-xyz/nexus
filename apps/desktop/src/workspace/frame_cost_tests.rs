//! What `Workspace::render` costs on frames where only a view inside it changed. Ignored by default: run it with
//! `cargo test -p nexus-desktop-gpui frame_cost -- --ignored --nocapture` and compare the lines before and after a
//! change. Timing in a debug build on a shared machine is rough; the synced count is exact.

use crate::workspace::{Auth, View, Workspace};
use gpui_kit::{Task, TestAppContext};

#[gpui_kit::test]
#[ignore = "a measurement, not a check"]
fn frame_cost_while_typing(cx: &mut TestAppContext) {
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
        workspace.view = View::Chat;
        workspace.composer.text.update(cx, |text, cx| text.focus(window, cx));
        cx.notify();
    });
    cx.run_until_parked();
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
