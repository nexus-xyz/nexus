//! #2758: a cloud session not made yet (its agent waits on sign-in, for one) opens no shell on this computer. Its view
//! is a draft, so the Workbench's scope is its project's, whose shells are this computer's.
use super::*;
// `super::*` brings in a `test` item that shadows the built-in attribute `gpui_kit::test` expands to.
use core::prelude::v1::test;
use gpui_kit::{TestAppContext, VisualTestContext};

fn pending(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (workspace, cx, _) = crate::workspace::cloud_view::start_failure_tests::pending(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.side.terminal_factory = TerminalSet::for_view_test;
        workspace.sync_side(window, cx);
    });
    (workspace, cx)
}

#[gpui_kit::test]
fn a_cloud_session_not_made_yet_opens_no_shell_on_this_computer(cx: &mut TestAppContext) {
    let (workspace, cx) = pending(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        // New shell, from the Commands tab or the command palette.
        workspace.new_side_terminal(window, cx);
        assert!(workspace.side.terminal().is_none(), "no shell opens on this computer");
        assert!(workspace.side.showing(Tool::Terminal), "the Commands tab shows");
        // Run on a shell block opens no shell either, and shows the tab that says why.
        workspace.side.tool = Tool::Files;
        workspace.run_in_side_terminal("ls", None, window, cx);
        assert!(workspace.side.terminals.is_empty(), "no shell set on this computer");
        assert!(workspace.side.showing(Tool::Terminal), "the Commands tab shows");
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("cloud-unmade-terminal").is_some(), "the tab says why");
    assert!(
        cx.debug_bounds("commands-empty-shell").is_none(),
        "with no New shell to click"
    );
}

/// The bottom panel's shells are this computer's too: it opens none, says why, and hides one the project already had.
#[gpui_kit::test]
fn the_bottom_panel_shows_no_shell_of_this_computer_for_a_cloud_session_not_made_yet(cx: &mut TestAppContext) {
    let (workspace, cx) = pending(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.side.bottom_beta = true;
        let scope = workspace.side_scope(cx);
        assert!(
            workspace.side.scope.as_ref() == Some(&scope),
            "the Workbench is on the project"
        );
        let refused = workspace.bottom_shell_set(&scope, true, window, cx).err();
        assert_eq!(
            refused,
            Some(crate::i18n::tr(super::super::cloud_unmade::NO_SHELL).to_string()),
            "it says why"
        );
        assert!(workspace.side.terminals.is_empty(), "no shell set on this computer");
        // A shell the local New session form opened in the same project, before the cloud start.
        let dir = std::env::temp_dir();
        workspace.ensure_local_terminal_at(dir.clone(), window, cx);
        workspace.side.bottom.shown = Some((scope, dir));
        assert!(workspace.bottom_terminal().is_none(), "the panel hides it");
    });
}
