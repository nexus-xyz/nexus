//! The sections over the projects: a session in one shows there alone and counts there alone, and a section shows
//! five rows before "Show N more", as a project does.

use crate::code::CodeSession;
use crate::workspace::{CodeProject, Workspace};
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};

pub(super) fn session(id: &str, project: &str) -> CodeSession {
    let summary = serde_json::from_value(serde_json::json!({
        "id": id, "projectId": project, "title": id, "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0,
        "nexusSessions": [], "contextTokens": null, "contextWindow": null,
        "createdAt": 0, "updatedAt": 1, "archived": false
    }))
    .unwrap();
    CodeSession::of(summary)
}

pub(super) fn project(id: &str, sessions: Vec<CodeSession>) -> CodeProject {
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

/// A window with `projects` in its sidebar.
pub(super) fn fixture(
    cx: &mut TestAppContext,
    projects: Vec<CodeProject>,
) -> (Entity<Workspace>, &mut VisualTestContext) {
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
        workspace.projects = projects;
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

fn top(cx: &mut VisualTestContext, selector: &'static str) -> f32 {
    f32::from(
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is drawn"))
            .origin
            .y,
    )
}

#[gpui_kit::test]
fn a_section_sits_over_the_projects_and_its_sessions_leave_their_project(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(
        cx,
        vec![
            project("gateway", vec![session("one", "gateway"), session("two", "gateway")]),
            project("desktop", vec![session("three", "desktop")]),
        ],
    );
    let week = workspace.update_in(cx, |workspace, _, cx| {
        let groups = &mut workspace.groups.groups;
        let week = groups.add_section("Release week", 1);
        groups.file_in_section("one", Some(&week));
        groups.file_in_section("two", Some(&week));
        groups.file_in_section("three", Some(&week));
        cx.notify();
        week
    });
    cx.run_until_parked();
    let head = format!("section-{week}").leak();
    assert!(
        top(cx, head) < top(cx, "project-gateway"),
        "the section is over the projects"
    );
    for row in ["code-one-title", "code-two-title", "code-three-title"] {
        assert!(top(cx, row) > top(cx, head), "{row} is under the section");
        assert!(top(cx, row) < top(cx, "project-gateway"), "{row} is not in its project");
    }
    // Each counts only in the section: the projects keep no count.
    assert!(cx.debug_bounds("project-count-gateway").is_none());
    assert!(cx.debug_bounds("project-count-desktop").is_none());
    // Back in its project, it counts there again.
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.groups.groups.file_in_section("two", None);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("project-count-gateway").is_some());
    assert!(top(cx, "code-two-title") > top(cx, "project-gateway"));
}

#[gpui_kit::test]
fn a_section_shows_five_rows_then_show_more(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let ids: Vec<String> = (0..7).map(|at| format!("s{at}")).collect();
    let sessions = ids.iter().map(|id| session(id, "gateway")).collect();
    let (workspace, cx) = fixture(cx, vec![project("gateway", sessions)]);
    let week = workspace.update_in(cx, |workspace, _, cx| {
        let groups = &mut workspace.groups.groups;
        let week = groups.add_section("Release week", 1);
        for id in &ids {
            groups.file_in_section(id, Some(&week));
        }
        cx.notify();
        week
    });
    cx.run_until_parked();
    let drawn = |cx: &mut VisualTestContext| {
        ids.iter()
            .filter(|id| cx.debug_bounds(format!("code-{id}-title").leak()).is_some())
            .count()
    };
    assert_eq!(drawn(cx), 5);
    let more = format!("section-show-more-{week}").leak();
    assert!(cx.debug_bounds(more).is_some(), "Show 2 more");
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.sidebar.edit(cx, |sidebar, cx| {
            sidebar.section_show_all.insert(week.clone());
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert_eq!(drawn(cx), 7, "Show more shows them all");
    assert!(cx.debug_bounds(more).is_none());
}

#[gpui_kit::test]
fn an_empty_section_says_how_to_fill_it(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx, vec![project("gateway", vec![session("one", "gateway")])]);
    let week = workspace.update_in(cx, |workspace, _, cx| {
        let week = workspace.groups.groups.add_section("Release week", 1);
        cx.notify();
        week
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds(format!("section-{week}").leak()).is_some());
    assert!(
        cx.debug_bounds("project-count-gateway").is_some(),
        "its project keeps its row"
    );
}
