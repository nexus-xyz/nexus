//! The Usage overview's summary: the primary budget view beside the metric figures.
//!
//! Both the desktop page and the browser app draw this composition. The caller supplies the primary budget view.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::palette::Palette;
use crate::tokens::GROUP_RADIUS;

/// Wrap the metrics below the budget when the two columns do not fit.
const PRIMARY_MIN_W: f32 = 400.;

/// The metrics column's width beside the primary view.
const METRICS_W: f32 = 400.;

/// One metric figure: its name, its value, and a short note under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metric {
    pub label: String,
    pub value: String,
    pub note: String,
}

/// The summary card: one surface holding the caller's primary view and its metrics, split by hairlines.
/// The metrics share aligned columns without their own fills.
pub fn summary(primary: Div, metrics: Vec<Metric>, palette: Palette) -> Div {
    let count = metrics.len();
    v_flex()
        .debug_selector(|| "usage-summary".into())
        .w_full()
        .min_w(px(0.))
        .rounded(px(GROUP_RADIUS))
        .border_1()
        .border_color(palette.border)
        .bg(palette.raised)
        .overflow_hidden()
        .child(
            // The row sits 1 px up and left inside the clipping card, so only the divider between the columns shows.
            h_flex()
                .flex_wrap()
                .items_stretch()
                .ml(px(-1.))
                .mt(px(-1.))
                .child(
                    primary
                        .flex_grow(1000.)
                        .flex_basis(px(PRIMARY_MIN_W))
                        .min_w(px(0.))
                        .justify_center()
                        .px(px(24.))
                        .py(px(20.)),
                )
                .child(
                    div()
                        .debug_selector(|| "usage-figures".into())
                        .grid()
                        .grid_cols(2)
                        .flex_grow(1.)
                        .flex_basis(px(METRICS_W))
                        .min_w(px(0.))
                        .border_l_1()
                        .border_t_1()
                        .border_color(palette.border)
                        .children(metrics.into_iter().enumerate().map(|(ix, metric)| {
                            cell(ix, metric, palette).when(ix + 1 == count && count % 2 == 1, |last| last.col_span(2))
                        })),
                ),
        )
}

fn cell(ix: usize, metric: Metric, palette: Palette) -> Div {
    let Metric { label, value, note } = metric;
    v_flex()
        .debug_selector(move || format!("usage-metric-{ix}"))
        .min_w(px(0.))
        .gap(px(2.))
        .px(px(12.))
        .py(px(10.))
        .when(ix % 2 == 1, |cell| cell.border_l_1().border_color(palette.border))
        .when(ix >= 2, |cell| cell.border_t_1().border_color(palette.border))
        .child(
            div()
                .debug_selector(move || format!("usage-metric-label-{ix}"))
                .min_w(px(0.))
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(palette.muted)
                .child(label),
        )
        .child(
            div()
                .debug_selector(move || format!("usage-metric-value-{ix}"))
                .min_w(px(0.))
                .text_size(px(20.))
                .line_height(px(26.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.strong)
                .child(value),
        )
        .child(
            div()
                .debug_selector(move || format!("usage-metric-note-{ix}"))
                .min_w(px(0.))
                .min_h(px(17.))
                .text_size(px(13.))
                .line_height(px(17.))
                .text_color(palette.muted)
                .child(note),
        )
}
