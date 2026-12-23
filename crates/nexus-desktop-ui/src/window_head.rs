//! The window's head: the 44px bar at the top of the window (`tokens::HEAD`) and the sidebar's end of it, with the
//! sidebar toggle, Search, and Back and Forward. Every app that shows the sidebar draws it here: the desktop app's
//! Workspace, and the browser app. The host adds its buttons' actions and the rest of the bar (the title, the
//! Workbench's toggles). Moved from the app's `workspace/mod.rs`.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::base::Button;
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
            tokens::TRAFFIC_LIGHTS + 2.
        } else {
            0.
        }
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

/// A 28px icon button in the title bar.
pub fn bar_button(id: &'static str, icon: Lucide, palette: Palette) -> Stateful<Div> {
    bar_icon(div().id(id), icon, palette)
}

fn bar_icon<E: Styled + StatefulInteractiveElement + ParentElement>(button: E, icon: Lucide, palette: Palette) -> E {
    button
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
pub fn nav_button(id: &'static str, icon: Lucide, enabled: bool, palette: Palette) -> Button {
    // The Base button keeps its position in the Tab order if navigation disables it while it has focus.
    let button = Button::new(id).disabled(!enabled).debug_selector(move || id.into());
    let button = if enabled {
        bar_icon(button, icon, palette).focus_visible(move |style| {
            style.shadow(vec![BoxShadow {
                color: palette.muted,
                ..palette.focus_ring_inside()
            }])
        })
    } else {
        button
            .size(px(28.))
            .child(glyph(icon, palette.icon).size(px(16.)).opacity(0.4))
    };
    // GPUI normally transfers focus on any press. Leave it on the composer for auxiliary buttons too.
    button.on_any_mouse_down(|event, window, _| {
        if event.button != MouseButton::Left {
            window.prevent_default();
        }
    })
}

/// A press on `element` starts no window text selection, and still bubbles to what is under it. For space that moves
/// the window: on Wayland the compositor keeps the release of a window move, so a selection the press began would
/// never end, and the pointer moving over text afterwards would select it.
pub fn without_text_selection<E: InteractiveElement>(element: E) -> E {
    element.on_mouse_down(MouseButton::Left, |_, _, cx| {
        gpui_kit::base::GlobalState::suppress_text_selection(cx)
    })
}

/// The columns under the window's head, beside the sidebar card: the session and the Workbench. One hairline runs along
/// their top, under both column heads, and meets the divider between them, which starts under it.
pub fn under_head(palette: Palette) -> Div {
    h_flex()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .debug_selector(|| "under-head".into())
        .border_t(px(tokens::HAIRLINE))
        .border_color(palette.border)
}

#[cfg(test)]
#[path = "window_head_tests.rs"]
mod tests;
