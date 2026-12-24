//! A setup script in a Code session's timeline: its command, how long it took and how it ended, opening to its output.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::glyph;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tokens::FIGURE_FONT;
use nexus_session_types::{event::SetupStatus, setup_timeline::SetupRow};

use crate::rows::Click;

/// How the row stands.
pub struct SetupState<'a> {
    pub open: bool,
    /// Stop was asked for.
    pub stopping: bool,
    /// Where its output is scrolled to.
    pub scroll: Option<&'a ScrollHandle>,
}

/// The script's row. `toggle` opens or folds it; `stop` stops a script that runs, and without it Stop does not show.
pub fn setup_row(
    ix: usize,
    row: &SetupRow,
    state: SetupState<'_>,
    palette: Palette,
    toggle: impl Click,
    stop: Option<impl Click>,
) -> AnyElement {
    let SetupState { open, stopping, scroll } = state;
    let running = row.status == SetupStatus::Running;
    let color = if row.is_error() {
        palette.destructive
    } else {
        palette.muted
    };
    let row_header = h_flex()
        .id(("setup-row", ix))
        .w_full()
        .gap(px(8.))
        .px(px(8.))
        .py(px(6.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .child(glyph(Lucide::SquareTerminal, palette.faint).size(px(15.)))
        .child(div().text_size(px(13.)).child("Setup script"))
        .child(
            div()
                .flex_1()
                .truncate()
                .font_family(FIGURE_FONT)
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(row.command.clone()),
        )
        .children(row.duration_ms.map(|ms| {
            div()
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(format!("{:.1} s", ms as f64 / 1000.))
        }))
        .child(div().text_size(px(12.)).text_color(color).child(row.tag()))
        .child(
            glyph(
                if open {
                    Lucide::ChevronDown
                } else {
                    Lucide::ChevronRight
                },
                palette.faint,
            )
            .size(px(14.)),
        )
        .on_click(toggle);
    let mut column = v_flex().w_full().gap(px(6.)).child(row_header);
    if open {
        let output = if row.output.trim().is_empty() {
            if running {
                "Running in the new worktree…".into()
            } else {
                "No output.".into()
            }
        } else {
            format!("{}{}", if row.clipped { "…\n" } else { "" }, row.output)
        };
        column = column.child(
            div()
                .id(("setup-output", ix))
                .max_h(px(260.))
                .overflow_y_scroll()
                .when_some(scroll, |output, scroll| output.track_scroll(scroll))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(palette.raised)
                .font_family(FIGURE_FONT)
                .text_size(px(12.))
                .text_color(color)
                .child(output),
        );
        if running {
            let stop = stop.map(|stop| {
                div()
                    .id(("setup-stop", ix))
                    .px(px(10.))
                    .py(px(5.))
                    .rounded(px(7.))
                    .bg(palette.hover)
                    .text_size(px(12.))
                    .child(if stopping { "Stopping…" } else { "Stop" })
                    .when(!stopping, |button| button.cursor_pointer().on_click(stop))
            });
            column =
                column.child(
                    h_flex()
                        .gap(px(8.))
                        .justify_between()
                        .child(
                            div().flex_1().text_size(px(12.)).text_color(palette.faint).child(
                                "The agent starts when this ends. You can write now; your messages wait for it.",
                            ),
                        )
                        .children(stop),
                );
        }
        if let Some(problem) = row.problem() {
            column = column.child(div().text_size(px(12.)).text_color(palette.faint).child(problem));
        }
    }
    column.into_any_element()
}
