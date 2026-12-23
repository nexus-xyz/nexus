//! Settings › Appearance › "Reduce motion": every animation shows its end, and a repeating one holds still. The switch
//! is the app's own; the system's setting applies too.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::zoom;

use crate::change::RowStatus;
use crate::kit;

/// The switch, `on` or not. `change` runs with what a click asks for; `status` is what happened to the last change.
pub fn render(
    on: bool,
    status: Option<&RowStatus>,
    palette: Palette,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement + use<> {
    let detail = if zoom::system_reduces_motion() {
        tr("Shows things in place, with no slides or breathing dots. Your system asks for it too.")
    } else {
        tr("Shows things in place, with no slides or breathing dots. Off, your system's setting still applies.")
    };
    let row = h_flex()
        .pt(px(14.))
        .gap(px(16.))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(div().text_size(px(13.)).child(tr("Reduce motion")))
                .child(kit::note(detail, palette)),
        )
        .children(status.and_then(|status| status.tag(palette)))
        .child(
            kit::switch("settings-reduce-motion", on, false, palette)
                .on_click(move |_, window, cx| change(&!on, window, cx)),
        );
    v_flex().child(row).children(
        status
            .and_then(RowStatus::failure)
            .map(|why| kit::error_line(why, palette).mt(px(6.))),
    )
}
