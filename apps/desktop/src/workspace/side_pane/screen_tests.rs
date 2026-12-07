//! Headless: `render` brings the Workbench's screen steps (`follow_side_screen`) up to date only on frames where the
//! Workspace changed. A frame where only the composer changed leaves them alone, since they would find nothing to do.
use super::*;
use core::prelude::v1::test;
use gpui_kit::{TestAppContext, VisualTestContext};

fn new_session_screen(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let gateway = crate::gateway::Gateway::for_view_test(crate::code_run::runtime());
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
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
        workspace.code = None;
        workspace.runner = None;
        workspace.auth = crate::workspace::Auth::SignedIn;
        workspace.view = View::NewCode;
        workspace.code_form.project = None;
        workspace.side.terminal_factory = TerminalSet::for_view_test;
        workspace
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.composer.text.update(cx, |text, cx| text.focus(window, cx));
    });
    (workspace, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn on_home(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, _| workspace.side.home.home)
}

#[gpui_kit::test]
fn the_workbench_follows_the_screen_only_on_frames_where_the_workspace_changed(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = new_session_screen(cx);
    // The first keystroke and the focus settle first, as in `frame_cost_tests.rs`.
    cx.simulate_input("h");
    draw(cx);
    assert!(on_home(&workspace, cx), "New session is the home screen");
    // A change the Workspace was not told about, then a frame where only the composer changed.
    workspace.update(cx, |workspace, _| workspace.view = View::Chat);
    cx.simulate_input("e");
    draw(cx);
    assert!(on_home(&workspace, cx), "the screen steps did not run");
    workspace.update(cx, |_, cx| cx.notify());
    draw(cx);
    assert!(
        !on_home(&workspace, cx),
        "the Workspace changed: the Workbench follows the chat"
    );
}
