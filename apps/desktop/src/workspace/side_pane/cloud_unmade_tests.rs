//! #2758: a cloud session not made yet (its agent waits on sign-in, for one) opens no shell on this computer. Its view
//! is a draft, so the Workbench's scope is its project's, whose shells are this computer's.
use super::*;
use core::prelude::v1::test;
use gpui_kit::TestAppContext;

#[gpui_kit::test]
fn a_cloud_session_not_made_yet_opens_no_shell_on_this_computer(cx: &mut TestAppContext) {
    let (workspace, cx, _) = crate::workspace::cloud_view::start_failure_tests::pending(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.side.terminal_factory = TerminalSet::for_view_test;
        // New shell, from the Commands tab or the command palette.
        workspace.new_side_terminal(window, cx);
        assert!(workspace.side.terminal().is_none(), "no shell opens on this computer");
        assert!(workspace.side.showing(Tool::Terminal), "the Commands tab shows");
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("cloud-unmade-terminal").is_some(), "the tab says why");
    assert!(
        cx.debug_bounds("commands-empty-shell").is_none(),
        "with no New shell to click"
    );
    // The bottom panel's terminal is this computer's too.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.side.bottom_beta = true;
        assert!(workspace.open_bottom_panel(true, window, cx).is_none());
        assert!(workspace.side.terminals.is_empty(), "no shell set on this computer");
    });
}
