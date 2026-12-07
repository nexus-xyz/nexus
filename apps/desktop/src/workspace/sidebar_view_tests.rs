//! The sidebar is a view of its own: what changes only it draws only it, and what it asks of the window arrives as an
//! event.

use std::cell::Cell;
use std::rc::Rc;

use super::{Sidebar, SidebarEvent};
use crate::workspace::overlay::OverlaySlot;
use crate::workspace::pane::{Region, drawn};
use crate::workspace::{Auth, Workspace};
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};

fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, Entity<Sidebar>, &mut VisualTestContext) {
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
    workspace.update(cx, |workspace, cx| {
        workspace.auth = Auth::SignedIn;
        cx.notify();
    });
    cx.run_until_parked();
    let sidebar = workspace.read_with(cx, |workspace, _| workspace.sidebar.view.clone());
    (workspace, sidebar, cx)
}

#[gpui_kit::test]
fn a_fold_a_hover_and_a_drag_in_the_sidebar_draw_it_and_not_the_window(cx: &mut TestAppContext) {
    let (workspace, sidebar, cx) = fixture(cx);
    let workspace_notifies = Rc::new(Cell::new(0));
    let sidebar_notifies = Rc::new(Cell::new(0));
    let _watch = cx.update(|_, cx| {
        let (workspace_seen, sidebar_seen) = (workspace_notifies.clone(), sidebar_notifies.clone());
        (
            cx.observe(&workspace, move |_, _| workspace_seen.set(workspace_seen.get() + 1)),
            cx.observe(&sidebar, move |_, _| sidebar_seen.set(sidebar_seen.get() + 1)),
        )
    });
    let drawn_before = drawn::count(Region::Sidebar);

    sidebar.update(cx, |sidebar, cx| sidebar.fold_project("p", true, cx));
    sidebar.update(cx, |sidebar, cx| {
        sidebar.hovered_chat = Some("chat".into());
        cx.notify();
    });
    sidebar.update(cx, |sidebar, cx| {
        sidebar.archived_open = true;
        cx.notify();
    });
    cx.run_until_parked();

    assert!(sidebar_notifies.get() > 0, "the sidebar is told");
    assert_eq!(workspace_notifies.get(), 0, "the window around it is left be");
    assert!(drawn::count(Region::Sidebar) > drawn_before, "the sidebar draws again");
    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.sidebar.state(cx).folded_projects.contains("p"));
    });
}

#[gpui_kit::test]
fn a_change_to_the_windows_data_draws_the_sidebar_too(cx: &mut TestAppContext) {
    let (workspace, _sidebar, cx) = fixture(cx);
    let before = drawn::count(Region::Sidebar);
    workspace.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert!(
        drawn::count(Region::Sidebar) > before,
        "the rows show the Workspace's lists, so they draw when it changes"
    );
}

#[gpui_kit::test]
fn what_the_sidebar_asks_for_arrives_at_the_window_as_an_event(cx: &mut TestAppContext) {
    let (workspace, sidebar, cx) = fixture(cx);
    workspace.read_with(cx, |workspace, _| assert!(workspace.overlay.palette().is_none()));
    sidebar.update(cx, |_, cx| cx.emit(SidebarEvent::OpenSearch));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(
            workspace.overlay.palette().is_some(),
            "the Search row opens the palette"
        );
    });

    sidebar.update(cx, |_, cx| cx.emit(SidebarEvent::OpenInbox));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(
            matches!(workspace.view, crate::workspace::View::Inbox),
            "the Inbox row opens the inbox"
        );
    });
}
