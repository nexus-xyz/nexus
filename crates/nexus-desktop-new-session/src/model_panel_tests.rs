// Not `super::*`: that brings GPUI's `test` macro in over the standard one.
use super::{PanelParts, enter_hint, panel_keys, render_model_panel, render_model_status};
use crate::menus::model_panel_width;
use crate::missing_agents::MissingRow;
use crate::test_host::FakeHost;
use core::prelude::v1::test;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::event::SessionAgent;

#[test]
fn enter_names_what_it_does_on_the_cursors_row() {
    assert_eq!(enter_hint(None, false), "↵ pick");
    assert_eq!(enter_hint(Some(MissingRow::Fold(2)), false), "↵ open");
    assert_eq!(enter_hint(Some(MissingRow::Fold(2)), true), "↵ close");
    assert_eq!(
        enter_hint(Some(MissingRow::Agent(SessionAgent::Nexus)), true),
        "↵ install"
    );
}

fn panel(_: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    panel_of(600., cx)
}

fn panel_of(width: f32, cx: &mut Context<FakeHost>) -> AnyElement {
    let palette = FakeHost::palette();
    let parts = PanelParts {
        width,
        frosted: false,
        search: div().into_any_element(),
        list: div().debug_selector(|| "rows".into()).h(px(20.)).into_any_element(),
        keys: panel_keys(enter_hint(None, false), true, palette),
        detail: Some(div().debug_selector(|| "detail".into()).h(px(20.)).into_any_element()),
    };
    div()
        .size_full()
        .child(div().debug_selector(|| "outside".into()).size(px(20.)))
        .child(render_model_panel(parts, palette, cx))
        .into_any_element()
}

fn status(_: &FakeHost, cx: &mut Context<FakeHost>) -> AnyElement {
    div()
        .size_full()
        .child(div().debug_selector(|| "outside".into()).size(px(20.)))
        .child(render_model_status(
            300.,
            "Checking agents and models…".into(),
            FakeHost::palette(),
            cx,
        ))
        .into_any_element()
}

#[gpui_kit::test]
fn the_panel_draws_its_parts_and_a_click_outside_dismisses_it(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(|_, _| FakeHost::showing(panel));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    for part in ["launch-model-menu", "rows", "detail"] {
        assert!(cx.debug_bounds(part).is_some(), "{part} is drawn");
    }
    let inside = cx.debug_bounds("detail").expect("detail").center();
    cx.simulate_mouse_down(inside, MouseButton::Left, Modifiers::none());
    view.read_with(cx, |host, _| assert_eq!(host.dismissed, 0, "a click inside keeps it"));
    let outside = cx.debug_bounds("outside").expect("outside").center();
    cx.simulate_mouse_down(outside, MouseButton::Left, Modifiers::none());
    view.read_with(cx, |host, _| assert_eq!(host.dismissed, 1));
}

#[gpui_kit::test]
fn the_status_line_dismisses_on_a_click_outside(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(|_, _| FakeHost::showing(status));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("launch-model-status").is_some());
    let outside = cx.debug_bounds("outside").expect("outside").center();
    cx.simulate_mouse_down(outside, MouseButton::Left, Modifiers::none());
    view.read_with(cx, |host, _| assert_eq!(host.dismissed, 1));
}

#[gpui_kit::test]
fn a_phone_has_the_detail_under_the_list(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (_, cx) = cx.add_window_view(|_, _| FakeHost::showing(|_, cx| panel_of(model_panel_width(390.), cx)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let [panel, list, detail] = ["launch-model-menu", "launch-model-list", "launch-model-detail"]
        .map(|part| cx.debug_bounds(part).unwrap_or_else(|| panic!("{part} is drawn")));
    assert!(detail.top() >= list.bottom() && detail.bottom() <= panel.bottom());
    assert_eq!(detail.size.width, panel.size.width);
}
