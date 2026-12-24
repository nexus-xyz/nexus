//! The pill buttons of the Assistant's cards and views.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_settings::kit as ui;
use nexus_desktop_ui::palette::Palette;

/// The boards' pill button: 28px tall, round, with a hairline ring and no fill.
pub fn pill(id: impl Into<ElementId>, text: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    pill_base(id, text, palette).hover(|style| style.bg(palette.hover))
}

/// A pill's shape and words, without its hover.
fn pill_base(id: impl Into<ElementId>, text: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    ui::focusable(h_flex().id(id), palette)
        .flex_none()
        .h(px(28.))
        .px(px(12.))
        .justify_center()
        .rounded(px(14.))
        .border_1()
        .border_color(palette.border)
        .text_size(px(12.5))
        .text_color(palette.foreground)
        .whitespace_nowrap()
        .cursor_pointer()
        .child(text.into())
}

/// The boards' filled pill: the one primary action.
pub fn primary_pill(id: impl Into<ElementId>, text: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    ui::focusable_filled(pill_base(id, text, palette), palette)
        .bg(palette.primary)
        .border_color(palette.primary)
        .text_color(palette.primary_foreground)
        .hover(|style| style.opacity(0.9))
}

/// A pill that does nothing now: faint, while a change is sent.
pub fn quiet_pill(id: impl Into<ElementId>, text: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    pill_base(id, text, palette).opacity(0.5).cursor_default()
}

/// The boards' red pill: an action that ends something, such as Revoke all.
pub fn danger_pill(id: impl Into<ElementId>, text: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    ui::focusable_filled(pill_base(id, text, palette), palette)
        .bg(palette.destructive)
        .border_color(palette.destructive)
        .text_color(gpui_kit::white())
        .hover(|style| style.opacity(0.9))
}
