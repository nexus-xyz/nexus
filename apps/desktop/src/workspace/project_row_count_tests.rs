//! A project row's session count: drawn when the project has sessions, and no empty space for it when it has none.

use crate::code::CodeSession;
use crate::workspace::overlay::OverlaySlot as _;
use crate::workspace::{CodeProject, Workspace};
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};

fn session(id: &str, project: &str) -> CodeSession {
    let summary = serde_json::from_value(serde_json::json!({
        "id": id, "projectId": project, "title": id, "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0,
        "nexusSessions": [], "contextTokens": null, "contextWindow": null,
        "createdAt": 0, "updatedAt": 1, "archived": false
    }))
    .unwrap();
    CodeSession::of(summary)
}

fn project(id: &str, sessions: Vec<CodeSession>) -> CodeProject {
    CodeProject {
        id: id.into(),
        name: id.into(),
        branch: Some("main".into()),
        pinned: false,
        remotes: vec![],
        machine: None,
        added_at: 0,
        empty_workspace: false,
        sessions,
    }
}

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
        workspace.projects = vec![
            project("busy", vec![session("one", "busy"), session("two", "busy")]),
            project("empty", vec![]),
        ];
        workspace.sidebar.edit(cx, |sidebar, _| {
            sidebar.folded_projects.insert("busy".into());
            sidebar.folded_projects.insert("empty".into());
        });
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

#[gpui_kit::test]
fn a_plain_project_row_is_a_code_projects_with_a_menu_in_place_of_remove(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx);
    let id = workspace.update_in(cx, |workspace, _, cx| {
        let id = workspace.groups.groups.add("Nexus", 1).expect("a plain project");
        cx.notify();
        id
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds(format!("plain-{id}").leak()).is_some(),
        "the plain project's head is drawn"
    );
    assert!(
        cx.debug_bounds(format!("project-count-{id}").leak()).is_none(),
        "with no sessions it keeps no count slot, as a Code project"
    );
    // "⋯" opens the same project menu a Code project's does, here with Remove.
    workspace.update_in(cx, |workspace, _, cx| workspace.toggle_project_menu(&id, &[], cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(workspace.overlay.project_menu().map(String::as_str), Some(id.as_str()));
    });
    let menu = cx
        .debug_bounds(format!("plain-project-menu-{id}").leak())
        .expect("its menu is drawn");
    // Remove's label fits whole: the row's padding, icon and gap (8 + 16 + 8 + 8), the box's padding (4 + 4) and its
    // 1px outline (2), around the label's own width.
    let label = crate::workspace::sidebar_groups::REMOVE_PLAIN;
    let needed = cx.update(|window, _| {
        let run = window.text_style().to_run(label.len());
        let line = window.text_system().shape_line(
            label.into(),
            gpui_kit::px(crate::workspace::sidebar::ROW_TEXT),
            &[run],
            None,
        );
        f32::from(line.width) + 40. + 8. + 2.
    });
    assert!(
        f32::from(menu.size.width) >= needed,
        "the menu ({:?}) holds Remove's whole label ({needed}px)",
        menu.size.width
    );
}

#[gpui_kit::test]
fn an_empty_project_keeps_no_space_for_a_count(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (_workspace, cx) = fixture(cx);
    assert!(
        cx.debug_bounds("project-count-busy").is_some(),
        "a project with sessions shows its count"
    );
    assert!(
        cx.debug_bounds("project-count-empty").is_none(),
        "a project with no sessions has no count slot"
    );
}
