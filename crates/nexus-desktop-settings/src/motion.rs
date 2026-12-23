//! Settings › Appearance › "Reduce motion": every animation shows its end, and a repeating one holds still. The switch
//! is the app's own; the system's setting applies too.

use gpui_kit::*;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::zoom;

use crate::change::RowStatus;
use crate::switch_row::{self, SwitchRow};

/// The switch, `on` or not. `change` runs with what a click asks for; `status` is what happened to the last change.
pub fn render(
    on: bool,
    status: Option<&RowStatus>,
    palette: Palette,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
    let detail = if zoom::system_reduces_motion() {
        tr("Shows things in place, with no slides or breathing dots. Your system asks for it too.")
    } else {
        tr("Shows things in place, with no slides or breathing dots. Off, your system's setting still applies.")
    };
    let row = SwitchRow {
        id: "settings-reduce-motion",
        title: tr("Reduce motion"),
        detail,
        on,
        locked: false,
        status,
    };
    switch_row::render(row, palette, change)
}
