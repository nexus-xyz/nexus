//! How the where line (project, section, machine) fits beside the launch chips under a new session's composer. A
//! crowded strip used to truncate every chip at once, so the project and its section read "N…" and "No se…" while the
//! machine kept half its name. The machine is the one chip its icon tells apart, so its name goes first; only then do
//! the project and the section truncate.
//!
//! Each frame shapes the machine's name (a layer in the where line) and measures what the strip's spacer has past its
//! minimum (a layer in the spacer). The spacer at its minimum means the left half is full: the name goes. The name
//! comes back once the spacer has room for it and [`SLACK`] more, so a line at the edge does not flicker.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;

use super::Workspace;

/// The strip's spacer between its halves, at its narrowest (`Workspace::strip`).
pub(super) const SPACER_MIN: f32 = 8.;
/// Extra room the machine's name needs to come back.
const SLACK: f32 = 8.;
/// A where chip at its widest, and as its icon alone (`where_chip`).
const CHIP_MAX: f32 = 240.;
const ICON_CHIP: f32 = 28.;
/// A named chip around its name: 8 padding each side, the 14 icon and the 6 gap after it.
const NAMED_CHROME: f32 = 8. + 14. + 6. + 8.;
/// A menu's chip adds its chevron, after a 6 gap.
const CHEVRON: f32 = 6. + 14.;

/// What naming a chip adds to the line, over its icon alone: `text` is its name's shaped width, `menu` whether it has a
/// chevron.
pub(super) fn name_width(text: f32, menu: bool) -> f32 {
    let named = (NAMED_CHROME + text + if menu { CHEVRON } else { 0. }).min(CHIP_MAX);
    (named - ICON_CHIP).max(0.)
}

/// Whether the machine is named, from whether it `was` and the last layout. `spare` is what the strip's spacer had past
/// its minimum; `extra` is what naming the machine adds ([`name_width`]).
pub(super) fn named(was: bool, spare: f32, extra: f32) -> bool {
    if was {
        // The spacer at its minimum: the left half is full and its chips would truncate.
        spare > 0.5
    } else {
        spare >= extra + SLACK
    }
}

/// Whether the where line names its machine, and what naming it adds, as the frames measure them.
#[derive(Clone)]
pub(super) struct WhereFit {
    named: Rc<Cell<bool>>,
    extra: Rc<Cell<f32>>,
}

impl Default for WhereFit {
    fn default() -> Self {
        Self {
            named: Rc::new(Cell::new(true)),
            extra: Rc::new(Cell::new(0.)),
        }
    }
}

impl WhereFit {
    /// Whether the machine chip shows its name, or its icon alone.
    pub(super) fn machine_named(&self) -> bool {
        self.named.get()
    }

    /// A layer in the where line that shapes the machine's `names` (each with whether its chip has a chevron) and
    /// records what naming them adds. No names: the line draws its machine as an icon anyway.
    pub(super) fn measure_names(&self, names: Vec<(SharedString, bool)>) -> impl IntoElement {
        let extra = self.extra.clone();
        canvas(
            move |_, window, _| {
                let width = names
                    .iter()
                    .map(|(name, menu)| name_width(text_width(window, name), *menu))
                    .sum();
                extra.set(width);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// A layer in the strip's spacer that measures its room, names or unnames the machine, and draws the window again
    /// when that changed. It draws after the where line, so this frame's names are shaped.
    pub(super) fn measure_spare(&self, cx: &mut Context<Workspace>) -> impl IntoElement {
        let fit = self.clone();
        let workspace = cx.weak_entity();
        canvas(
            move |bounds, _, cx| {
                let spare = f32::from(bounds.size.width) - SPACER_MIN;
                let next = named(fit.named.get(), spare, fit.extra.get());
                if next != fit.named.get() {
                    fit.named.set(next);
                    let workspace = workspace.clone();
                    cx.defer(move |cx| {
                        let _ = workspace.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// A where chip's name, shaped at the chips' 13px.
fn text_width(window: &mut Window, text: &str) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let run = window.text_style().to_run(text.len());
    f32::from(
        window
            .text_system()
            .shape_line(text.to_string().into(), px(13.), &[run], None)
            .width,
    )
}

#[cfg(test)]
#[path = "where_fit_tests.rs"]
mod tests;
