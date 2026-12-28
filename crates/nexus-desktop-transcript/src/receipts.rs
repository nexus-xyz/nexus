//! The receipt under a message: sent, read, or what it waits for.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::palette::Palette;

use crate::message_actions;
use crate::reading::Receipt;

/// The receipt under a message, at its right: one check once sent, two once read, quiet. While the message is
/// hovered the words fade in beside them ("Read 14:02", "Sent") with the rest of the footer (`frame`); hidden, they
/// keep their place, so nothing moves.
pub fn render_receipt(
    seq: i64,
    receipt: Receipt,
    agent: &str,
    frame: Option<message_actions::Frame>,
    palette: Palette,
) -> AnyElement {
    let clock = |at: i64| {
        chrono::DateTime::from_timestamp_millis(at)
            .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
            .unwrap_or_default()
    };
    // The words fade in with the message's hover; its accessible name says them in full.
    let (words, name): (String, SharedString) = match receipt {
        Receipt::Sent => ("Sent".into(), format!("Sent, not read by {agent} yet").into()),
        Receipt::Read(Some(at)) => (
            format!("Read {}", clock(at)),
            format!("Read by {agent} at {}", clock(at)).into(),
        ),
        Receipt::Read(None) => ("Read".into(), format!("Read by {agent}").into()),
    };
    let check = || Icon::new(Lucide::Check).size(px(12.)).text_color(palette.faint);
    h_flex()
        .id(("user-read", seq as u64))
        .debug_selector(|| "user-read".into())
        .flex_none()
        .h(px(24.))
        .pl(px(4.))
        .gap(px(4.))
        .text_size(px(12.))
        .text_color(palette.faint)
        .aria_label(name)
        .child(message_actions::fade(
            "user-read-words",
            div().whitespace_nowrap().child(words),
            frame,
        ))
        .child(
            h_flex()
                .debug_selector(|| "user-read-checks".into())
                .child(check())
                .when(matches!(receipt, Receipt::Read(_)), |checks| {
                    checks.child(div().ml(px(-7.)).child(check()))
                }),
        )
        .into_any_element()
}

/// The receipt under a message Nexus holds that the agent does not have yet, such as one on its way to a cloud machine
/// that is starting: one check, as a sent message's, with what it waits for beside it. The words always show: the
/// message has no hover footer while it waits, and they say why it has not been read.
pub fn render_waiting_receipt(
    id: impl Into<ElementId>,
    words: SharedString,
    tip: SharedString,
    palette: Palette,
) -> AnyElement {
    h_flex()
        .id(id)
        .debug_selector(|| "waiting-receipt".into())
        .flex_none()
        .h(px(24.))
        .pl(px(4.))
        .gap(px(4.))
        .text_size(px(12.))
        .text_color(palette.faint)
        .aria_description(tip)
        .child(div().whitespace_nowrap().child(words))
        .child(Icon::new(Lucide::Check).size(px(12.)).text_color(palette.faint))
        .into_any_element()
}
