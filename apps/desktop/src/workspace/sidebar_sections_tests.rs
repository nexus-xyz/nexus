//! The sections over the projects: a session in one shows there alone and counts there alone, and a section shows
//! five rows before "Show N more", as a project does.

use crate::code::CodeSession;
use crate::workspace::overlay::OverlaySlot as _;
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
fn a_pinned_session_leads_its_section_with_or_without_a_dragged_order(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let mut pinned = session("three", "desktop");
    pinned.pinned = true;
    let (workspace, cx) = fixture(
        cx,
        vec![
            project("gateway", vec![session("one", "gateway"), session("two", "gateway")]),
            project("desktop", vec![pinned]),
        ],
    );
    let week = workspace.update_in(cx, |workspace, _, cx| {
        let groups = &mut workspace.groups.groups;
        let week = groups.add_section("Release week", 1);
        for id in ["one", "two", "three"] {
            groups.file_in_section(id, Some(&week));
        }
        cx.notify();
        week
    });
    cx.run_until_parked();
    // Moved in from the menu or the head: no order yet, and the pin still leads, though its project comes later.
    assert!(top(cx, "code-three-title") < top(cx, "code-one-title"));
    assert!(top(cx, "code-three-title") < top(cx, "code-two-title"));
    // A drop among its rows keeps an order that puts it last: the pin still leads.
    workspace.update_in(cx, |workspace, _, cx| {
        let order = ["two", "one", "three"].map(String::from).to_vec();
        let key = crate::project_groups::section_key(&week);
        workspace.groups.groups.set_session_order(&key, order);
        cx.notify();
    });
    cx.run_until_parked();
    // Once the rows have glided to their places (`sidebar_hold.rs`).
    cx.executor().advance_clock(crate::motion::UI_LONG * 2);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(top(cx, "code-three-title") < top(cx, "code-two-title"));
    assert!(top(cx, "code-two-title") < top(cx, "code-one-title"));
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
fn move_to_section_files_a_session_and_its_project_takes_it_back(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(
        cx,
        vec![project(
            "gateway",
            vec![session("one", "gateway"), session("two", "gateway")],
        )],
    );
    let week = workspace.update_in(cx, |workspace, window, cx| {
        let week = workspace.groups.groups.add_section("Release week", 1);
        workspace.toggle_session_menu("one", false, window, cx);
        workspace.set_menu_page(super::super::session_menu::MenuPage::MoveToSection, cx);
        week
    });
    cx.run_until_parked();
    // The page: the sections, the session's own project (checked: it is in no section), then New section.
    for item in [
        format!("session-section-{week}-one"),
        "session-section-project-one".into(),
        "session-section-new-one".into(),
    ] {
        assert!(cx.debug_bounds(item.clone().leak()).is_some(), "{item} is on the page");
    }
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.move_to_section("one", Some(week.clone()), cx)
    });
    cx.run_until_parked();
    let filed = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            workspace
                .groups
                .groups
                .section_of("one")
                .map(|section| section.id.clone())
        })
    };
    assert_eq!(filed(&workspace, cx), Some(week.clone()));
    assert!(
        workspace.read_with(cx, |workspace, _| workspace.overlay.session_menu().is_none()),
        "the menu closes"
    );
    let head = format!("section-{week}").leak();
    assert!(top(cx, "code-one-title") > top(cx, head));
    assert!(top(cx, "code-one-title") < top(cx, "project-gateway"));
    // Its project, from the same page, takes it back.
    workspace.update_in(cx, |workspace, _, cx| workspace.move_to_section("one", None, cx));
    cx.run_until_parked();
    assert_eq!(filed(&workspace, cx), None);
    assert!(top(cx, "code-one-title") > top(cx, "project-gateway"));
}

#[gpui_kit::test]
fn a_new_section_is_named_in_place_and_esc_takes_an_empty_one_away(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(cx, vec![project("gateway", vec![session("one", "gateway")])]);
    let sections = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            workspace
                .groups
                .groups
                .sections()
                .iter()
                .map(|section| section.name.clone())
                .collect::<Vec<_>>()
        })
    };
    // From a project's menu: its head shows the field, and Esc takes the empty section away.
    workspace.update_in(cx, |workspace, window, cx| workspace.new_section(None, window, cx));
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("section-rename").is_some(),
        "the name is typed in the head"
    );
    assert_eq!(sections(&workspace, cx), ["New section"]);
    workspace.update_in(cx, |workspace, _, cx| {
        assert!(workspace.finish_section_rename(true, cx))
    });
    cx.run_until_parked();
    assert!(sections(&workspace, cx).is_empty());
    assert!(cx.debug_bounds("section-rename").is_none());
    // Named, Enter keeps it under its name.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.new_section(None, window, cx);
        let renaming = workspace.org_scope.project_ui.section_renaming.as_ref().unwrap();
        renaming
            .input
            .clone()
            .update(cx, |input, cx| input.set_value("  Bugs  ", window, cx));
        workspace.finish_section_rename(false, cx);
    });
    cx.run_until_parked();
    assert_eq!(sections(&workspace, cx), ["Bugs"]);
    // From a session's menu, the session goes in it, so Esc keeps it, with the name it had.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.new_section(Some("one".into()), window, cx);
        workspace.finish_section_rename(true, cx);
    });
    cx.run_until_parked();
    assert_eq!(sections(&workspace, cx), ["New section", "Bugs"]);
    let first = workspace.read_with(cx, |workspace, _| workspace.groups.groups.sections()[0].id.clone());
    assert_eq!(
        workspace.read_with(cx, |workspace, _| workspace
            .groups
            .groups
            .section_of("one")
            .map(|section| section.id.clone())),
        Some(first)
    );
}

#[gpui_kit::test]
fn a_section_head_menu_renames_reorders_and_deletes_with_undo(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = fixture(
        cx,
        vec![project(
            "gateway",
            vec![session("one", "gateway"), session("two", "gateway")],
        )],
    );
    // "week" is added last, so it is on top: [week, bugs].
    let (bugs, week) = workspace.update_in(cx, |workspace, _, cx| {
        let groups = &mut workspace.groups.groups;
        let bugs = groups.add_section("Bugs", 1);
        let week = groups.add_section("Release week", 2);
        groups.file_in_section("one", Some(&week));
        groups.file_in_section("two", Some(&week));
        groups.set_session_order(
            &crate::project_groups::section_key(&week),
            vec!["two".into(), "one".into()],
        );
        workspace.toggle_section_menu(&week, cx);
        (bugs, week)
    });
    cx.run_until_parked();
    // ⋯ and its menu, drawn as the board's: Rename, Move up (off on the top section), Move down, Delete section.
    assert!(cx.debug_bounds(format!("section-more-{week}").leak()).is_some());
    for item in ["rename", "move-up", "move-down", "delete"] {
        let selector = format!("section-{item}-{week}").leak();
        assert!(cx.debug_bounds(selector).is_some(), "{item} is in the menu");
    }
    let order = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            workspace
                .groups
                .groups
                .sections()
                .iter()
                .map(|section| section.id.clone())
                .collect::<Vec<_>>()
        })
    };
    // Move up on the top section does nothing; Move down takes it under Bugs.
    workspace.update_in(cx, |workspace, _, cx| workspace.move_section(&week, true, cx));
    assert_eq!(order(&workspace, cx), [week.clone(), bugs.clone()]);
    workspace.update_in(cx, |workspace, _, cx| workspace.move_section(&week, false, cx));
    cx.run_until_parked();
    assert_eq!(order(&workspace, cx), [bugs.clone(), week.clone()]);
    assert!(
        workspace.read_with(cx, |workspace, _| workspace.overlay.section_menu().is_none()),
        "the menu closes"
    );
    assert!(top(cx, format!("section-{bugs}").leak()) < top(cx, format!("section-{week}").leak()));
    // Rename edits the name in the head.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.begin_section_rename(&week, false, window, cx);
        let input = workspace
            .org_scope
            .project_ui
            .section_renaming
            .as_ref()
            .unwrap()
            .input
            .clone();
        input.update(cx, |input, cx| input.set_value("Ship week", window, cx));
        workspace.finish_section_rename(false, cx);
    });
    // Delete: no session goes; they are back in their project, and Undo puts the section back as it was.
    let notice = workspace.update_in(cx, |workspace, _, cx| workspace.delete_section(&week, cx));
    cx.run_until_parked();
    assert_eq!(order(&workspace, cx), std::slice::from_ref(&bugs));
    assert!(
        top(cx, "code-one-title") > top(cx, "project-gateway"),
        "back in its project"
    );
    assert!(cx.debug_bounds("project-count-gateway").is_some());
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.run_notice_action(notice.expect("a notice with Undo"), window, cx)
    });
    cx.run_until_parked();
    assert_eq!(order(&workspace, cx), [bugs, week.clone()]);
    workspace.read_with(cx, |workspace, _| {
        let groups = &workspace.groups.groups;
        assert_eq!(groups.sections()[1].name, "Ship week");
        assert_eq!(groups.section_sessions(&week).len(), 2);
        assert_eq!(
            groups.session_order(&crate::project_groups::section_key(&week)),
            ["two", "one"]
        );
    });
    assert!(
        top(cx, "code-one-title") < top(cx, "project-gateway"),
        "in its section again"
    );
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
