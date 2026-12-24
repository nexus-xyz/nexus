//! Headless: the session and the Workbench start right under the window's head, at one y, with no line between. The
//! divider between the panes runs on up through the head. The close button takes the open button's place.
use super::*;
use crate::workspace::machine_source::MachineSource;
use core::prelude::v1::test;
use gpui_kit::{Bounds, Pixels, TestAppContext, VisualTestContext};

const ID: &str = "head-rule";

fn session(cx: &mut TestAppContext, open: bool, maximized: bool) -> &mut VisualTestContext {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            std::sync::Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace.code = None;
        workspace.runner = None;
        workspace.auth = crate::workspace::Auth::SignedIn;
        workspace.sidebar.open = true;
        let mut view = crate::workspace::code_view::new_code_view(ID.into(), window, cx);
        view.loaded = true;
        workspace.view = View::Code(view);
        workspace.side.fixture_session(ID);
        workspace.side.open = open;
        workspace.side.select_tool(Tool::Files);
        workspace.side.maximized = maximized;
        workspace
    });
    cx.update(|window, _| window.activate_window());
    draw(cx);
    // The slide runs on the motion's clock: draw again once it has settled.
    cx.executor().advance_clock(crate::motion::PANEL * 2);
    draw(cx);
    cx
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
}

/// The box under the head. It reaches the window's right edge.
fn under(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    let under = bounds(cx, "under-head");
    let viewport = cx.update(|window, _| window.viewport_size().width);
    assert_eq!(under.right(), viewport, "it reaches the window's right edge");
    under
}

#[gpui_kit::test]
fn both_panes_start_right_under_their_heads(cx: &mut TestAppContext) {
    let cx = session(cx, true, false);
    let under = under(cx);
    let head = bounds(cx, "title-bar-content");
    let side_head = bounds(cx, "side-head");
    let pane = bounds(cx, "side-pane");
    assert_eq!(head.bottom(), under.top(), "the session's head ends on them");
    assert_eq!(side_head.bottom(), under.top(), "the Workbench's head ends on them");
    assert_eq!(side_head.size.height, head.size.height, "both heads share one height");
    assert!(
        under.left() < pane.left() && pane.right() == under.right(),
        "they fill the window beside the sidebar: {under:?}, pane {pane:?}"
    );
    assert_eq!(pane.top(), under.top(), "the divider starts under the head");
    assert_eq!(
        side_head.left(),
        pane.left(),
        "the divider runs on up through the head at one x"
    );
}

#[gpui_kit::test]
fn the_head_holds_with_the_workbench_closed(cx: &mut TestAppContext) {
    let cx = session(cx, false, false);
    let under = under(cx);
    assert_eq!(bounds(cx, "title-bar-content").bottom(), under.top());
    assert!(cx.debug_bounds("side-pane").is_none(), "the Workbench is closed");
}

#[gpui_kit::test]
fn the_head_holds_with_the_workbench_maximized(cx: &mut TestAppContext) {
    let cx = session(cx, true, true);
    let under = under(cx);
    assert_eq!(bounds(cx, "side-head").bottom(), under.top());
    assert_eq!(
        bounds(cx, "side-pane").left(),
        under.left(),
        "the Workbench fills the area under the head"
    );
}

/// `button` is as far in from the window's right edge as from its top. Where the app draws the window's own buttons
/// (Windows), they are the edge.
fn even_in_the_corner(cx: &mut VisualTestContext, button: &'static str) {
    let edge =
        cx.update(|window, _| window.viewport_size().width - px(crate::title_bar::window_controls_width(window)));
    let bounds = bounds(cx, button);
    assert_eq!(edge - bounds.right(), bounds.top(), "{button}: {bounds:?}");
}

#[gpui_kit::test]
fn the_button_that_opens_the_workbench_sits_even_in_the_corner(cx: &mut TestAppContext) {
    even_in_the_corner(session(cx, false, false), "toggle-side-pane");
}

#[gpui_kit::test]
fn the_button_that_closes_the_workbench_takes_the_same_place(cx: &mut TestAppContext) {
    even_in_the_corner(session(cx, true, false), "side-close");
}
