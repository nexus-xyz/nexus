// Not `super::*`: that brings GPUI's `test` macro in over the standard one.
use super::{WhereLook, render_where_line};
use crate::chips::ChipMark;
use crate::menus::LaunchMenu;
use crate::place::RunPlace;
use crate::test_host::FakeHost;
use core::prelude::v1::test;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;

fn look(plain: bool) -> WhereLook {
    WhereLook {
        plain,
        project: "nexus".into(),
        short_project: false,
        project_by_tab: false,
        project_mark: None,
        section: None,
        machine: Some(RunPlace::ThisComputer),
        default_label: None,
        machine_icon_only: false,
        control_reason: None,
        workspace: (!plain).then(|| (Lucide::Folder, "Project folder".into())),
        measure: None,
        frosted: false,
    }
}

/// The strip too narrow for the place's name.
fn narrow_line(host: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    let mut look = look(false);
    look.machine = Some(RunPlace::Server {
        id: "s1".into(),
        name: "build-box".into(),
    });
    look.machine_icon_only = true;
    div()
        .w(px(600.))
        .child(render_where_line(host, look, FakeHost::palette(), cx))
        .into_any_element()
}

fn project_line(host: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    div()
        .w(px(600.))
        .child(render_where_line(host, look(false), FakeHost::palette(), cx))
        .into_any_element()
}

fn plain_line(host: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    let mut look = look(true);
    look.control_reason = Some("Another window controls this computer");
    div()
        .w(px(600.))
        .child(render_where_line(host, look, FakeHost::palette(), cx))
        .into_any_element()
}

#[gpui_kit::test]
fn each_chip_opens_its_own_menu_and_the_window_draws_its_body(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(|_, _| FakeHost::showing(project_line));
    for (chip, menu, body) in [
        ("launch-project", LaunchMenu::Project, "body-Project"),
        ("launch-machine", LaunchMenu::Machine, "body-Machine"),
        ("launch-workspace", LaunchMenu::Workspace, "body-Workspace"),
    ] {
        view.update(cx, |host, _| host.open = None);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let at = cx.debug_bounds(chip).unwrap_or_else(|| panic!("no {chip}")).center();
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        view.read_with(cx, |host, _| assert_eq!(host.open, Some(menu), "{chip}"));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds(body).is_some(), "{body} is drawn");
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    }
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds("launch-branch").is_none(),
        "a project has its own branch"
    );
}

fn marked_line(mark: ChipMark, host: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    let mut look = look(false);
    look.project_mark = Some((mark, "Checking that nexus can run in the cloud…".into()));
    div()
        .w(px(600.))
        .child(render_where_line(host, look, FakeHost::palette(), cx))
        .into_any_element()
}

fn checking_line(host: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    marked_line(ChipMark::Checking, host, cx)
}

fn attention_line(host: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    marked_line(ChipMark::Attention, host, cx)
}

/// While Cloud checks the project, its chip keeps its name and shows the ring; a project that can't run there shows the
/// alert. Either way the chip still opens the project menu.
#[gpui_kit::test]
fn the_project_chip_shows_the_cloud_check(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let lines: [(crate::test_host::Shows, &str); 2] = [
        (checking_line, "launch-project-checking"),
        (attention_line, "launch-project-attention"),
    ];
    for (line, selector) in lines {
        let (view, cx) = cx.add_window_view(move |_, _| FakeHost::showing(line));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds(selector).is_some(), "{selector}");
        let at = cx.debug_bounds("launch-project").expect("the chip").center();
        cx.simulate_click(at, Modifiers::none());
        view.read_with(cx, |host, _| {
            assert_eq!(host.open, Some(LaunchMenu::Project), "{selector}")
        });
    }
    let (_, cx) = cx.add_window_view(|_, _| FakeHost::showing(project_line));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds("launch-project-checking").is_none(),
        "no check, no ring"
    );
}

#[gpui_kit::test]
fn no_project_shows_no_branch_chip_and_names_why_this_computer_waits(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|_, _| FakeHost::showing(plain_line));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds("launch-branch").is_none(),
        "no project, nothing to branch"
    );
    assert!(cx.debug_bounds("launch-local-machine").is_some());
    assert!(cx.debug_bounds("launch-workspace").is_none());
}

/// The keyboard reaches the place chip, which then says the place in full, and Enter opens "Runs on". A press opens it
/// too, and leaves the focus where it was.
#[gpui_kit::test]
fn the_keyboard_reads_and_opens_a_narrow_place_chip(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(|_, _| FakeHost::showing(narrow_line));
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    draw(cx);
    let at = cx.debug_bounds("launch-machine").expect("the chip").center();
    cx.simulate_click(at, Modifiers::none());
    view.update(cx, |host, _| {
        assert_eq!(host.open.take(), Some(LaunchMenu::Machine));
    });
    draw(cx);
    assert!(
        cx.debug_bounds("launch-machine-hint").is_none(),
        "a press takes no focus"
    );
    cx.update(|window, cx| window.focus_next(cx));
    draw(cx);
    assert!(cx.debug_bounds("launch-machine-hint").is_some(), "the full name shows");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |host, _| assert_eq!(host.open, Some(LaunchMenu::Machine)));
}
