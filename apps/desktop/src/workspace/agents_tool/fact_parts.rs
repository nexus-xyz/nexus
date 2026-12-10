//! The parts the Overview's facts are drawn from: a headline number, a bar split into slices, and a legend row.
use super::rows::tabular;
use crate::palette::Palette;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

/// The fact's total: a 15 px number, what it counts in `faint`, and an optional note at the right.
pub(super) fn headline(total: String, unit: String, right: Option<(String, Hsla)>, p: Palette) -> impl IntoElement {
    h_flex()
        .w_full()
        .items_baseline()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::MEDIUM)
                .font_features(tabular())
                .text_color(p.foreground)
                .child(total),
        )
        .child(div().text_size(px(12.)).text_color(p.faint).child(unit))
        .children(right.map(|(note, color)| {
            div()
                .ml_auto()
                .text_size(px(12.))
                .font_features(tabular())
                .text_color(color)
                .child(note)
        }))
}

/// A 6 px bar on the `border` track, one slice per share (0 to 1), 1 px apart.
pub(super) fn split_bar(id: &'static str, slices: &[(f32, Hsla)], p: Palette) -> Stateful<Div> {
    let mut bar = h_flex()
        .id(id)
        .debug_selector(move || id.into())
        .w_full()
        .h(px(6.))
        .gap(px(1.))
        .rounded_full()
        .overflow_hidden()
        .bg(p.border);
    for (share, color) in slices {
        bar = bar.child(div().h_full().w(relative(*share)).bg(*color));
    }
    bar
}

/// One legend row: a 6 px dot in its slice's color, the label in `muted`, the amount, and its share in `faint`.
pub(super) fn legend_row(color: Hsla, label: String, amount: String, share: String, p: Palette) -> impl IntoElement {
    h_flex()
        .w_full()
        .h(px(22.))
        .gap_2()
        .child(div().flex_none().size(px(6.)).rounded_full().bg(color))
        .child(div().flex_1().min_w(px(0.)).truncate().text_color(p.muted).child(label))
        .child(
            div()
                .flex_none()
                .font_features(tabular())
                .text_color(p.foreground)
                .child(amount),
        )
        .child(
            div()
                .flex_none()
                .w(px(40.))
                .text_right()
                .text_size(px(11.5))
                .font_features(tabular())
                .text_color(p.faint)
                .child(share),
        )
}

/// A quiet line under a fact: how it was measured or who reports it.
pub(super) fn hint(text: &'static str, p: Palette) -> impl IntoElement {
    div().text_size(px(12.)).text_color(p.faint).child(text)
}
