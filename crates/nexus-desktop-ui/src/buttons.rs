//! The page buttons and their parts: the control height, the focus ring, the soft lift and the three button kinds
//! (filled, secondary, quiet). Settings, the command tray and every other page draw their buttons with these.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::palette::Palette;

/// The height of every button and text field on a page.
pub const CONTROL_HEIGHT: f32 = 28.;

/// The fill of a picked chip or segment: a step above `selected`, so it reads in dark where `hover` and `selected`
/// are a shade apart.
pub fn thumb(palette: Palette) -> Hsla {
    palette.thumb
}

/// A soft drop under a filled surface in light; nothing in dark, where the fill alone lifts it.
pub fn lift(palette: Palette) -> Vec<BoxShadow> {
    if palette.dark {
        Vec::new()
    } else {
        vec![BoxShadow {
            color: black().opacity(0.06),
            offset: point(px(0.), px(1.)),
            blur_radius: px(2.),
            spread_radius: px(0.),
            inset: false,
        }]
    }
}

/// Keyboard focus for a page control. GPUI synthesizes clicks from Enter and Space for focused elements.
/// A ring outside the bounds keeps layout stable, including the 33px switch.
pub fn focusable(control: Stateful<Div>, palette: Palette) -> Stateful<Div> {
    control.tab_index(0).focus_visible(move |style| {
        style.shadow(vec![BoxShadow {
            color: palette.muted,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(2.),
            inset: false,
        }])
    })
}

/// A pressed button's opacity: the dip that shows the press landed. A disabled button has no pressed state.
pub const PRESSED: f32 = 0.8;

/// A button's shape, 28px tall, with no fill or hover yet.
pub fn button_base(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    h_flex()
        .id(id)
        .flex_none()
        .h(px(CONTROL_HEIGHT))
        .px(px(12.))
        .justify_center()
        .rounded(px(crate::tokens::radius::CONTROL))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(text.into())
}

/// A secondary button: a soft fill that deepens on hover.
pub fn button(id: impl Into<ElementId>, text: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    // `selected` in dark, so the fill still reads on a raised card; the soft grey in light.
    focusable(button_base(id, text), palette)
        .bg(if palette.dark { palette.selected } else { palette.hover })
        .text_color(palette.foreground)
        .hover(|style| style.bg(thumb(palette)))
        .active(|style| style.opacity(PRESSED))
}

/// A quiet button inside a row: text only until hovered. Set its text color after for a red one.
pub fn ghost_button(id: impl Into<ElementId>, text: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    focusable(button_base(id, text), palette)
        .text_color(palette.muted)
        .hover(|style| style.bg(palette.hover))
        .active(|style| style.opacity(PRESSED))
}

/// The page's main action, filled.
pub fn primary_button(id: impl Into<ElementId>, text: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    focusable(h_flex().id(id), palette)
        .flex_none()
        .h(px(CONTROL_HEIGHT))
        .px(px(12.))
        .justify_center()
        .rounded(px(crate::tokens::radius::CONTROL))
        .bg(palette.primary)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.primary_foreground)
        .cursor_pointer()
        .hover(|style| style.opacity(0.9))
        .active(|style| style.opacity(PRESSED))
        .child(text.into())
}
