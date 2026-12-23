//! The window's head: the 44px bar at the top of the window (`tokens::HEAD`) and the sidebar's end of it, with the
//! sidebar toggle, Search, and Back and Forward. Every app that shows the sidebar draws it here: the desktop app's
//! Workspace, and the browser app. The host adds its buttons' actions and the rest of the bar (the title, the
//! Workbench's toggles). Moved from the app's `workspace/mod.rs`.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{TitleBar, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::buttons::glyph;
use crate::palette::Palette;
use crate::{frost, tokens};

/// What GPUI Kit's bar pads its content with for the window controls: 80 on macOS, 12 elsewhere (the browser too).
/// The head reaches back over it and sets its own.
pub const KIT_INSET: f32 = if cfg!(target_os = "macos") { 80. } else { 12. };

/// The head's start: 10 in, `frost::INSET` more inside the sidebar card, and the traffic lights' slot on macOS.
pub fn lead(in_card: bool) -> f32 {
    10. + if in_card { frost::INSET } else { 0. }
        + if cfg!(target_os = "macos") {
            lights_slot(ui_zoom())
        } else {
            0.
        }
}

/// The macOS traffic lights' slot in a head, in the app's pixels: the lights, whose size the app's zoom does not
/// change, and the room on both sides, which it does.
pub fn lights_slot(zoom: f32) -> f32 {
    30. + tokens::TRAFFIC_LIGHTS_SPAN / zoom
}

/// The traffic lights' top-left in the window, in macOS points, for a 44 head that starts `inset` below the window's
/// top. The app's zoom moves the head's middle and macOS keeps the lights' size, so the middle is zoomed and half a
/// light is not. A main window sets it again when the zoom changes; GPUI reapplies it after a resize and fullscreen.
pub fn traffic_lights(inset: f32, zoom: f32) -> Point<Pixels> {
    point(
        px(tokens::TRAFFIC_LIGHT_X * zoom),
        px((inset + tokens::HEAD / 2.) * zoom - tokens::TRAFFIC_LIGHT_SIZE / 2.),
    )
}

/// The sidebar's end of the head, empty. Over the open sidebar (`open`, with `navigation` shown) it spans the sidebar's
/// `width` and its gutter, so Forward's icon ends 10 px in from the card's right edge; with the sidebar shut it ends 8
/// after its last button.
pub fn head(open: bool, navigation: bool, width: f32) -> Div {
    h_flex()
        .relative()
        .h_full()
        .flex_none()
        .ml(px(-KIT_INSET))
        .pl(px(lead(open && navigation)))
        .gap(px(2.))
        .when(open && navigation, |head| {
            head.w(px(width + frost::GUTTER)).pr(px(10. + frost::INSET))
        })
        .when(!open, |head| head.pr(px(8.)))
}

/// The bar. Every head is 44 (`tokens::HEAD`); GPUI Kit's is 34. No border on the bar: GPUI Kit's bottom border cut
/// across the sidebar's tone. It starts `frost::INSET` below the window's top, as the sidebar card does, and is clear:
/// the window's ground and the card show under it.
pub fn bar() -> TitleBar {
    TitleBar::new()
        .h(px(tokens::HEAD + frost::INSET))
        .pt(px(frost::INSET))
        .border_b_0()
        .bg(transparent_black())
}

/// The bar's content row, which the host fills with [`head`] and the rest. GPUI Kit's bar never shrinks below its
/// content's width, so a crowded title ran past the window's edge: a zero basis that grows takes the bar's width, not
/// its content's (`title_fit.rs`).
pub fn content() -> Stateful<Div> {
    without_text_selection(h_flex().id("title-bar-content"))
        .debug_selector(|| "title-bar-content".into())
        .h_full()
        .w(px(0.))
        .min_w(px(0.))
        .flex_grow(1.)
}

/// The open chat's row in the bar: its title, and what the host puts after it.
pub fn chat_title() -> Div {
    h_flex()
        .flex_1()
        .min_w(px(0.))
        .pl(px(16.))
        .pr(px(4.))
        .gap(px(4.))
        .text_size(px(13.))
}

/// The room after the head's last button, so its icon is as far in from the window's right edge as from its top.
pub const TRAIL: f32 = 8. + frost::INSET;

/// A 28px icon button in the title bar.
pub fn bar_button(id: &'static str, icon: Lucide, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(tokens::radius::CONTROL))
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .active(|style| style.opacity(0.8))
        .child(glyph(icon, palette.icon).size(px(16.)))
        // A press here is the button's, as a menu trigger's is (`MenuTrigger`): it must not start the title bar's
        // window move, which would take the release and the click with it. Registered first, so it runs after the
        // caller's own `on_mouse_down` and `on_click` listeners in the bubble phase. GPUI's press-to-focus runs
        // after it, so a `track_focus` on the button does not take the focus on a press.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Back or forward: faint, and inert, when there is nowhere to go.
pub fn nav_button(id: &'static str, icon: Lucide, enabled: bool, palette: Palette) -> Stateful<Div> {
    if enabled {
        bar_button(id, icon, palette)
    } else {
        div()
            .id(id)
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .child(glyph(icon, palette.icon).size(px(16.)).opacity(0.4))
    }
    .debug_selector(move || id.into())
}

/// A press on `element` starts no window text selection, and still bubbles to what is under it. For space that moves
/// the window: on Wayland the compositor keeps the release of a window move, so a selection the press began would
/// never end, and the pointer moving over text afterwards would select it.
pub fn without_text_selection<E: InteractiveElement>(element: E) -> E {
    element.on_mouse_down(MouseButton::Left, |_, _, cx| {
        gpui_kit::base::GlobalState::suppress_text_selection(cx)
    })
}

/// The columns under the window's head, beside the sidebar card: the session and the Workbench. No line parts them from
/// the head: the divider between them runs up through it.
pub fn under_head() -> Div {
    h_flex()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .debug_selector(|| "under-head".into())
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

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
}
