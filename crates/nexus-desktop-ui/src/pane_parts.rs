//! The parts every tool of a side pane shares: its bar's icon buttons, and what it says when it has nothing to show or
//! an error. Desktop's tools (`nexus-desktop-side`) and the browser app draw the same ones.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::message_text::MessageText;
use crate::palette::Palette;

/// How far a tool's content sits from the pane's edges: its first tab's icon, a terminal's text, the address field.
pub const INSET: f32 = 12.;

/// A tool's error where its content would be, placed as `note` places a message. A person can select the text and
/// copy it (Ctrl+C, Cmd+C on macOS, or the window's right-click Copy) into a bug report or a message to the agent.
/// The copy keys reach the selection because a press here gives the focus to the workspace, which tracks it, and
/// takes it from a text field (the composer, the commit message) that would take Ctrl+C itself.
pub fn error_note(id: impl Into<ElementId>, text: impl Into<SharedString>, palette: Palette) -> Div {
    centred().child(
        detail(palette)
            .debug_selector(|| "error-note".into())
            // Not centred: GPUI hit-tests a text's lines as if they start at its left edge, so a drag over a centred
            // line would select other characters than the ones under the pointer.
            .child(MessageText::new(id, text.into())),
    )
}

/// A centred empty state: an optional 28px icon, an optional 14px title, and a muted line under them.
pub fn empty_state(
    icon: Option<Lucide>,
    title: Option<&'static str>,
    detail_text: impl Into<SharedString>,
    palette: Palette,
) -> Div {
    centred()
        .when_some(icon, |state, icon| {
            state.child(Icon::new(icon).size(px(28.)).text_color(palette.faint).mb(px(6.)))
        })
        .when_some(title, |state, title| {
            state.child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.foreground)
                    .child(title),
            )
        })
        .child(detail(palette).text_center().child(detail_text.into()))
}

/// The column an empty state or an error sits in, centred in the tool.
fn centred() -> Div {
    v_flex()
        .flex_1()
        .min_h(px(0.))
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(32.))
        .pb(px(40.))
}

/// The muted 13px line under an empty state's title, or an error.
fn detail(palette: Palette) -> Div {
    div()
        .max_w(px(320.))
        .text_size(px(13.))
        .line_height(px(19.))
        .text_color(palette.muted)
}

/// A 26px icon button in a tool's own bar.
pub fn icon_button(id: impl Into<ElementId>, icon: Lucide, palette: Palette) -> Stateful<Div> {
    icon_button_when(id, icon, true, palette)
}

/// A 26px icon button that may be off: then `faint`, with no hover, and the caller leaves out its click.
pub fn icon_button_when(id: impl Into<ElementId>, icon: Lucide, enabled: bool, palette: Palette) -> Stateful<Div> {
    let button = div()
        .id(id)
        .size(px(26.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.));
    if enabled {
        button
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover))
            .active(|style| style.opacity(0.8))
            .child(Icon::new(icon).size(px(14.)).text_color(palette.icon))
    } else {
        button.child(Icon::new(icon).size(px(14.)).text_color(palette.faint.opacity(0.55)))
    }
}
