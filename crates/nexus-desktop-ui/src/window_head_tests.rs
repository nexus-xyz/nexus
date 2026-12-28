//! Back and Forward in the window head take the keyboard when enabled and stay out of Tab when disabled. The macOS
//! window buttons center on the head's icons.
use super::{lights_slot, nav_button, traffic_lights};
use crate::palette::Palette;
use crate::{frost, tokens};
use core::prelude::v1::test;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::Root;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::{cell::RefCell, rc::Rc};

type Clicks = Rc<RefCell<Vec<&'static str>>>;

struct Header {
    palette: Palette,
    back: bool,
    forward: bool,
    neighbors: bool,
    clicks: Clicks,
}

impl Render for Header {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let back = self.clicks.clone();
        let forward = self.clicks.clone();
        let neighbor = |id: &'static str| {
            let clicks = self.clicks.clone();
            div()
                .id(id)
                .size(px(28.))
                .tab_index(0)
                .on_click(move |_, _, _| clicks.borrow_mut().push(id))
        };
        div()
            .size_full()
            .when(self.neighbors, |row| row.child(neighbor("before")))
            .child(
                nav_button("back", Lucide::ArrowLeft, self.back, self.palette)
                    .on_click(move |_, _, _| back.borrow_mut().push("back")),
            )
            .child(
                nav_button("forward", Lucide::ArrowRight, self.forward, self.palette)
                    .on_click(move |_, _, _| forward.borrow_mut().push("forward")),
            )
            .when(self.neighbors, |row| row.child(neighbor("after")))
    }
}

fn header(cx: &mut TestAppContext, palette: Palette, back: bool, forward: bool) -> (Clicks, &mut VisualTestContext) {
    let clicks = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|_, _| Header {
        palette,
        back,
        forward,
        neighbors: false,
        clicks: clicks.clone(),
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (clicks, cx)
}

fn next(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.focus_next(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.focused(cx).is_some())
}

/// GPUI's `simulate_keystrokes` sends key down; add the key up that activates the focused control.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).expect("a key"),
    });
}

#[gpui_kit::test]
fn enabled_navigation_takes_focus_and_activates(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    for (dark, name) in [(false, "light"), (true, "dark")] {
        let (clicks, cx) = header(cx, Palette::nexus(dark), true, true);
        assert!(next(cx), "Tab reaches enabled Back ({name})");
        press(cx, "enter");
        assert_eq!(*clicks.borrow(), ["back"], "Enter presses enabled Back ({name})");
        next(cx);
        press(cx, "space");
        assert_eq!(
            *clicks.borrow(),
            ["back", "forward"],
            "Tab and Space press enabled Forward ({name})"
        );
    }
}

#[gpui_kit::test]
fn navigation_announces_its_name_role_and_state(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (_, cx) = header(cx, Palette::nexus(false), true, false);
    cx.update(|window, cx| {
        for enabled in [true, false] {
            let button = nav_button("back", Lucide::ArrowLeft, enabled, Palette::nexus(false))
                .aria_label("Back")
                .track_focus(&cx.focus_handle());
            let button = RenderOnce::render(button, window, cx).into_element();
            assert_eq!(button.a11y_role(), Some(Role::Button));
            let mut node = gpui::accesskit::Node::new(Role::Button);
            button.write_a11y_info(&mut node);
            assert_eq!(node.label(), Some("Back"));
            assert_eq!(node.is_disabled(), !enabled);
        }
    });
}

#[gpui_kit::test]
fn pointer_presses_do_not_move_focus_to_the_header(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (clicks, cx) = header(cx, Palette::nexus(false), true, false);
    let other = cx.update(|window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        focus
    });
    let position = cx.debug_bounds("back").expect("Back").center();
    for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        cx.simulate_mouse_down(position, button, Modifiers::none());
        assert!(cx.update(|window, _| other.is_focused(window)), "{button:?} press");
        cx.simulate_mouse_up(position, button, Modifiers::none());
    }
    assert_eq!(*clicks.borrow(), ["back"], "only left click activates Back");
}

#[gpui_kit::test]
fn tab_can_leave_a_button_that_just_became_disabled(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let clicks = Clicks::default();
    let header = cx.update(|cx| {
        cx.new(|_| Header {
            palette: Palette::nexus(false),
            back: true,
            forward: false,
            neighbors: true,
            clicks: clicks.clone(),
        })
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(header.clone(), window, cx));
    for (key, back, expected) in [
        ("tab", true, "before"),
        ("tab", true, "back"),
        ("tab", false, "forward"),
        ("shift-tab", true, "back"),
    ] {
        header.update(cx, |header, cx| {
            header.back = back;
            header.forward = !back;
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        press(cx, "enter");
        assert_eq!(clicks.borrow_mut().pop(), Some(expected), "{key} reaches {expected}");
    }
}

#[gpui_kit::test]
fn disabled_navigation_ignores_pointer_clicks(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (clicks, cx) = header(cx, Palette::nexus(false), false, false);
    for name in ["back", "forward"] {
        let center = cx.debug_bounds(name).expect("navigation button").center();
        cx.simulate_click(center, Modifiers::none());
    }
    assert!(clicks.borrow().is_empty(), "disabled navigation must not call the host");
}

#[gpui_kit::test]
fn disabled_navigation_stays_out_of_focus(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    for (dark, name) in [(false, "light"), (true, "dark")] {
        let (clicks, cx) = header(cx, Palette::nexus(dark), false, false);
        assert!(!next(cx), "disabled Back and Forward take no Tab stop ({name})");
        press(cx, "enter");
        press(cx, "space");
        assert!(
            clicks.borrow().is_empty(),
            "disabled Back and Forward do not activate ({name})"
        );
    }
}

#[test]
fn the_traffic_lights_center_on_the_heads_icons_at_every_text_size() {
    assert_eq!(traffic_lights(0., 1.), point(px(24.), px(15.)));
    for zoom in [0.5, 0.8, 1., 1.3, 2.] {
        let at = traffic_lights(frost::INSET, zoom);
        let lights = f32::from(at.y) + tokens::TRAFFIC_LIGHT_SIZE / 2.;
        let icons = (frost::INSET + tokens::HEAD / 2.) * zoom;
        assert!((lights - icons).abs() < 0.01, "{zoom}: lights {lights}, icons {icons}");
        // The first button starts after the last light.
        let end = f32::from(at.x) + tokens::TRAFFIC_LIGHTS_SPAN;
        let first = (10. + frost::INSET + lights_slot(zoom)) * zoom;
        assert!(first > end + 8., "{zoom}: lights end {end}, the first button {first}");
    }
}
