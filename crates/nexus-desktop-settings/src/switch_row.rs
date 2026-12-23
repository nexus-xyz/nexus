//! A setting with a switch, as a line of a page with no card: its name over what it does, what happened to its last
//! change, and the switch.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::palette::Palette;

use crate::change::RowStatus;
use crate::kit;

/// What the line says and shows.
pub struct SwitchRow<'a> {
    pub id: &'static str,
    pub title: SharedString,
    pub detail: SharedString,
    pub on: bool,
    /// It cannot change now: the switch is faint and takes no click.
    pub locked: bool,
    /// What happened to the last change.
    pub status: Option<&'a RowStatus>,
}

/// The line. `change` runs with what a click asks for.
pub fn render(row: SwitchRow<'_>, palette: Palette, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Div {
    let SwitchRow { on, locked, status, .. } = row;
    let line = h_flex()
        .pt(px(14.))
        .gap(px(16.))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(div().text_size(px(13.)).child(row.title))
                .child(kit::note(row.detail, palette)),
        )
        .children(status.and_then(|status| status.tag(palette)))
        .child(
            kit::switch(row.id, on, locked, palette)
                .debug_selector(|| row.id.into())
                .when(!locked, |switch| {
                    switch.on_click(move |_, window, cx| change(&!on, window, cx))
                }),
        );
    v_flex().child(line).children(
        status
            .and_then(RowStatus::failure)
            .map(|why| kit::error_line(why, palette).mt(px(6.))),
    )
}
