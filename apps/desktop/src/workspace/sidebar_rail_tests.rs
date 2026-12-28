//! The new design (Settings › Appearance › New design): off, the sidebar is today's; on, a rail of tabs picks the one
//! list beside it, Archived stays at the Work list's foot, and a session filed in a section shows only there.

use crate::code::CodeSession;
use crate::workspace::channels::ChannelsOpen;
use crate::workspace::gateway_chat::{
    self,
    tests::{Probe, account},
};
use crate::workspace::overlay::OverlaySlot;
use crate::workspace::{CodeProject, Workspace};
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};
use nexus_desktop_sidebar::rail::RailTab;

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
        remotes: vec!["git@example.com:acme/app.git".into()],
        machine: None,
        added_at: 0,
        empty_workspace: false,
        sessions,
    }
}

/// A signed-in window with `projects` in its sidebar.
fn fixture(cx: &mut TestAppContext, projects: Vec<CodeProject>) -> (Entity<Workspace>, &mut VisualTestContext) {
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

fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn pick(workspace: &Entity<Workspace>, tab: RailTab, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.sidebar.edit(cx, |sidebar, cx| sidebar.pick_rail(tab, cx));
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn with_the_setting_never_touched_the_sidebar_is_todays(cx: &mut TestAppContext) {
    let (_workspace, cx) = fixture(cx, vec![project("app", vec![session("one", "app")])]);
    assert!(!crate::paths::new_design(), "the new design starts off");
    assert!(drawn(cx, "sidebar-groups"), "today's list draws");
    assert!(!drawn(cx, "sidebar-rail"), "no rail");
}

#[gpui_kit::test]
fn on_the_rail_draws_and_its_tabs_change_the_list(cx: &mut TestAppContext) {
    crate::paths::set_new_design_in_memory(true);
    let (workspace, cx) = fixture(cx, vec![project("app", vec![session("one", "app")])]);
    assert!(drawn(cx, "sidebar-rail"));
    assert!(!drawn(cx, "sidebar-groups"), "today's list is gone");
    assert!(drawn(cx, "rail-work-list"), "Work shows first");
    assert!(drawn(cx, "code-one-title"));

    pick(&workspace, RailTab::Chat, cx);
    assert!(drawn(cx, "rail-chat-list"));
    assert!(!drawn(cx, "rail-work-list"));
    assert!(!drawn(cx, "code-one-title"), "sessions stay in Work");

    // Switching back off from Settings draws today's sidebar again.
    crate::paths::set_new_design_in_memory(false);
    workspace.update_in(cx, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert!(drawn(cx, "sidebar-groups"));
    assert!(!drawn(cx, "sidebar-rail"));
}

#[gpui_kit::test]
fn the_lists_buttons_line_up_with_the_heads(cx: &mut TestAppContext) {
    crate::paths::set_new_design_in_memory(true);
    let (_workspace, cx) = fixture(cx, vec![project("app", vec![session("one", "app")])]);
    let new = cx.debug_bounds("rail-work-new").expect("Work's plus");
    let forward = cx.debug_bounds("forward").expect("Forward, over it");
    assert_eq!(new.center().x, forward.center().x);
}

#[gpui_kit::test]
fn archived_stays_under_the_work_list(cx: &mut TestAppContext) {
    crate::paths::set_new_design_in_memory(true);
    let sessions = (0..30).map(|n| session(&format!("s{n}"), "app")).collect();
    let (_workspace, cx) = fixture(cx, vec![project("app", sessions)]);
    let list = cx.debug_bounds("rail-work-list").expect("the Work list draws");
    let archived = cx.debug_bounds("rail-archived").expect("Archived draws");
    assert!(
        archived.origin.y >= list.origin.y + list.size.height,
        "Archived sits under the list, not in it"
    );
}

#[gpui_kit::test]
fn a_session_in_a_section_shows_there_in_line_and_not_under_its_project(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    crate::paths::set_new_design_in_memory(true);
    let (workspace, cx) = fixture(
        cx,
        vec![project("app", vec![session("one", "app"), session("two", "app")])],
    );
    let week = workspace.update_in(cx, |workspace, _, cx| {
        let week = workspace.groups.groups.add_section("Release week", 1);
        workspace.groups.groups.file_in_section("one", Some(&week));
        cx.notify();
        week
    });
    cx.run_until_parked();
    let top = |cx: &mut VisualTestContext, selector: &'static str| {
        f32::from(
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} is drawn"))
                .origin
                .y,
        )
    };
    let head = format!("section-{week}").leak();
    let one = top(cx, "code-one-title");
    assert!(
        one > top(cx, head) && one < top(cx, "project-app"),
        "one shows in the section"
    );
    assert!(
        top(cx, "code-two-title") > top(cx, "project-app"),
        "two stays in its project"
    );
    // No project letter pushes a filed row in: its title lines up with every other row's, a cloud session's
    // included (a cloud session has no project here to take a letter from).
    let left = |cx: &mut VisualTestContext, selector: &'static str| {
        f32::from(
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} is drawn"))
                .origin
                .x,
        )
    };
    assert!(
        !drawn(cx, "project-letter-one"),
        "a filed row carries no project letter"
    );
    assert_eq!(
        left(cx, "code-one-title"),
        left(cx, "code-two-title"),
        "a filed row's title starts where a project's row's does"
    );
}

#[gpui_kit::test]
fn sections_and_projects_are_one_list_starting_with_todays_order(cx: &mut TestAppContext) {
    crate::paths::set_new_design_in_memory(true);
    let (workspace, cx) = fixture(cx, vec![project("app", vec![session("one", "app")])]);
    let week = workspace.update_in(cx, |workspace, _, cx| {
        let week = workspace.groups.groups.add_section("Release week", 1);
        cx.notify();
        week
    });
    cx.run_until_parked();
    let top = |cx: &mut VisualTestContext, selector: &'static str| {
        f32::from(
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} is drawn"))
                .origin
                .y,
        )
    };
    let head = format!("section-{week}").leak();
    assert!(
        top(cx, head) < top(cx, "project-app"),
        "with no order saved, the section is over the project"
    );

    // The order a drag keeps (`project_groups::mixed`): the project over the section.
    workspace.update_in(cx, |workspace, _, cx| {
        let listed = workspace
            .projects
            .iter()
            .map(|project| (project, project.sessions.iter().collect()))
            .collect();
        let keys = workspace.mixed_keys(listed, cx);
        assert_eq!(
            keys.len(),
            3,
            "the default section, the new one and the project: {keys:?}"
        );
        let section = crate::project_groups::section_key(&week);
        let mut order: Vec<String> = keys.iter().filter(|key| **key != section).cloned().collect();
        order.push(section);
        workspace.groups.groups.set_mixed_order(order);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        top(cx, "project-app") < top(cx, head),
        "the project moved over the section"
    );
}

/// A signed-in window with an organization, its channels and one chat with Nexus.
fn with_channels(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    crate::paths::set_new_design_in_memory(true);
    let probe = Probe::new();
    let (workspace, cx) = gateway_chat::tests::fixture(cx, &probe);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.org_scope.put_account(Some(account("org-a", "ada")), cx);
        workspace.org_scope.board = Some(ChannelsOpen::fixture(window, cx));
        workspace.chat_sessions.edit(cx, |chats| {
            chats.load_result(Ok(vec![crate::model::SessionSummary {
                id: "plan".into(),
                title: "Plan".into(),
                day: None,
                at_ms: None,
            }]))
        });
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

#[gpui_kit::test]
fn the_chat_tab_lists_the_channels_over_the_chats_with_nexus(cx: &mut TestAppContext) {
    let (workspace, cx) = with_channels(cx);
    pick(&workspace, RailTab::Chat, cx);
    let bounds = |cx: &mut VisualTestContext, selector: &'static str| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is drawn"))
    };
    let channels = bounds(cx, "board-new-group");
    let chats = bounds(cx, "rail-chats-head");
    assert!(channels.bottom() <= chats.top(), "people first, then Nexus");

    // Folding the chats leaves the channels.
    let head = chats.center();
    cx.simulate_click(head, gpui_kit::Modifiers::none());
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |workspace, cx| workspace.sidebar.state(cx).chats_folded));
    assert!(drawn(cx, "board-new-group"));

    // Another organization, with no channels: the last one's are gone, and the tab stays.
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.leave_org(cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(drawn(cx, "rail-chat-list"));
    assert!(!drawn(cx, "board-new-group") && !drawn(cx, "rail-chats-head"));
}

#[gpui_kit::test]
fn the_sidebar_is_the_same_card_with_and_without_channels(cx: &mut TestAppContext) {
    let (workspace, cx) = with_channels(cx);
    let with = cx.debug_bounds("sidebar-card").expect("the card, with channels");
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.org_scope.board = None;
        cx.notify();
    });
    cx.run_until_parked();
    let without = cx.debug_bounds("sidebar-card").expect("the card, without channels");
    assert_eq!(with, without);
}

#[gpui_kit::test]
fn work_gives_back_what_a_channel_covered(cx: &mut TestAppContext) {
    let (workspace, cx) = with_channels(cx);
    pick(&workspace, RailTab::Chat, cx);
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.org_scope.board_active = true;
        cx.notify();
    });
    cx.run_until_parked();
    pick(&workspace, RailTab::Work, cx);
    assert!(workspace.read_with(cx, |workspace, _| workspace.org_scope.active_board().is_none()));
}

#[gpui_kit::test]
fn the_picture_and_the_shortcut_open_the_organizations_on_every_tab(cx: &mut TestAppContext) {
    let (workspace, cx) = with_channels(cx);
    for tab in RailTab::ALL {
        pick(&workspace, tab, cx);
        assert!(
            drawn(cx, "rail-person-org"),
            "{tab:?}: the picture wears the organization"
        );
        let picture = cx.debug_bounds("rail-person").expect("the picture").center();
        cx.simulate_click(picture, gpui_kit::Modifiers::none());
        cx.run_until_parked();
        assert!(drawn(cx, "rail-orgs"), "{tab:?}: a click opens the organizations");
        switch(&workspace, cx);
        assert!(
            workspace.read_with(cx, |workspace, _| !workspace.overlay.person_menu()),
            "{tab:?}: the shortcut closes the same menu"
        );
    }
    // The person's own account wears no mark: there is no company to name.
    workspace.update_in(cx, |workspace, _, cx| {
        let mut own = account("org-a", "ada");
        own.personal = true;
        workspace.org_scope.put_account(Some(own), cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!drawn(cx, "rail-person-org"));

    // With no picture on screen, the shortcut still reaches the organizations.
    workspace.update_in(cx, |workspace, _, _| workspace.sidebar.open = false);
    switch(&workspace, cx);
    assert!(workspace.read_with(cx, |workspace, _| workspace.overlay.palette().is_some()));
}

fn switch(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| {
        super::rail_account::switch(workspace, window, cx);
    });
    cx.run_until_parked();
}
