//! An agent's window commands (`dispatch.rs`, `windows/agent.rs`): which window takes one, and what `window.read` tells.

use nexus_workbench::app_actions::WindowCommand;
use serde_json::json;

use super::code_view::CodeView;
use super::gateway_chat::tests::{Probe, fixture};
use super::{SettingsSection, View, Workspace};
use crate::pages::PageId;
use gpui_kit::{AnyWindowHandle, Entity, TestAppContext, VisualTestContext};

/// The app's window registry takes `workspace`'s window, as `windows::open_app_window` does.
fn register(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, probe: &Probe) -> AnyWindowHandle {
    let handle = workspace.update_in(cx, |_, window, _| window.window_handle());
    cx.cx.update(|cx| {
        crate::windows::retention_fixtures::register(
            std::sync::Arc::new(probe.clone()),
            handle,
            workspace.clone(),
            false,
            cx,
        )
    });
    handle
}

fn show_session(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, id: &str) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.view = View::Code(CodeView::new(id.into(), window, cx));
    });
}

fn target(cx: &mut VisualTestContext, thread: &str) -> Option<gpui_kit::WindowId> {
    cx.cx
        .update(|cx| crate::windows::agent_target(thread, cx).map(|(window, _)| window.window_id()))
}

/// The window that shows the calling session takes its command, else the window focused last; with none open, none
/// takes it and none opens.
#[gpui_kit::test]
fn a_command_goes_to_the_window_showing_the_caller_else_the_front(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let (first, cx) = fixture(cx, &probe);
    assert_eq!(target(cx, "s1"), None, "no app window yet");
    let first_window = register(&first, cx, &probe);
    let (second, cx) = fixture(cx, &probe);
    let second_window = register(&second, cx, &probe);
    show_session(&first, cx, "s1");
    assert_eq!(target(cx, "s1"), Some(first_window.window_id()));
    assert_eq!(
        target(cx, "s2"),
        Some(second_window.window_id()),
        "the front, opened last"
    );
    assert_eq!(cx.cx.update(|cx| crate::windows::app_workspaces(cx).len()), 2);
}

#[gpui_kit::test]
fn window_read_tells_the_open_session_the_side_pane_and_the_sidebar(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let (workspace, cx) = fixture(cx, &probe);
    show_session(&workspace, cx, "s1");
    workspace.update_in(cx, |workspace, window, cx| {
        assert!(workspace.shows_session("s1"));
        assert!(!workspace.shows_session("s2"));
        let shown = workspace.sidebar.open;
        let read = workspace
            .on_window_command(&WindowCommand::Read, window, cx)
            .expect("read");
        assert_eq!(read["view"], json!({"kind": "session", "id": "s1"}));
        assert_eq!(read["sidebar"], shown);
        assert_eq!(read["side_pane"], workspace.workbench_visible());
    });
}

#[test]
fn a_settings_view_reads_as_its_address_and_a_page_as_its_path() {
    let computer = super::dispatch::view_state(&View::Settings(SettingsSection::Page(PageId::DesktopApp)));
    assert_eq!(computer["kind"], "settings");
    assert!(
        computer["section"]
            .as_str()
            .is_some_and(|address| address.starts_with("computer")),
        "{computer}"
    );
    assert_eq!(
        super::dispatch::view_state(&View::Page(PageId::Usage)),
        json!({"kind": "page", "page": "usage"})
    );
}
