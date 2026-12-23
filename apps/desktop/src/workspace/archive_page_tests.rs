//! The session menu's Archive: one row, which opens a page with "Only this session" and "With its N subsessions"
//! when the session has open subsessions, and acts at once when it has none (page `pag_7ik96xSCbKYk`).

use crate::code::{CodeProject, CodeSession};
use crate::workspace::Workspace;
use crate::workspace::overlay::OverlaySlot as _;
use crate::workspace::session_menu::MenuPage;
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};

fn session(id: &str, parent: Option<&str>) -> CodeSession {
    let mut session = crate::workspace::session_keys::tests::session(id);
    session.parent = parent.map(Into::into);
    session
}

/// A window whose sidebar lists "lead" with its subsession "child", and "alone" with none.
fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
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
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.auth = crate::workspace::Auth::SignedIn;
        workspace.view = crate::workspace::View::Chat;
        workspace.projects = vec![CodeProject {
            id: "project".into(),
            name: "project".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: vec![],
            machine: None,
            added_at: 0,
            empty_workspace: false,
            sessions: vec![
                session("lead", None),
                session("child", Some("lead")),
                session("alone", None),
            ],
        }];
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

fn drawn(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.debug_bounds(selector.to_string().leak()).is_some()
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
        .center();
    cx.simulate_click(at, gpui_kit::Modifiers::none());
}

#[gpui_kit::test]
fn archive_opens_a_page_only_for_a_session_with_open_subsessions(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx);

    // The main page: one Archive row, no second archive row.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_session_menu("lead", false, window, cx)
    });
    cx.run_until_parked();
    assert!(drawn(cx, "session-archive-lead"));
    assert!(
        !drawn(cx, "session-archive-tree-lead"),
        "the tree choice is on the Archive page"
    );

    // Its row opens the page: back, then the two ways.
    click(cx, "session-archive-lead");
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .overlay
            .session_menu()
            .map(|menu| menu.page)),
        Some(MenuPage::Archive)
    );
    for row in [
        "session-back-lead",
        "session-archive-only-lead",
        "session-archive-tree-lead",
    ] {
        assert!(drawn(cx, row), "{row} is on the Archive page");
    }

    // A session with no subsessions: Archive acts at once, no page.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_session_menu("lead", false, window, cx);
        workspace.toggle_session_menu("alone", false, window, cx);
    });
    cx.run_until_parked();
    click(cx, "session-archive-alone");
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .overlay
            .session_menu()
            .map(|menu| menu.page)),
        None,
        "the menu closes: Archive acted"
    );
}
