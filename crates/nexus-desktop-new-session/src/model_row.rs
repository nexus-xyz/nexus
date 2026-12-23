//! One model row of the model panel: the maker's mark, the model's name, the agent that runs it, the digit that picks
//! a pinned row, and a check on the picked one. The window works out what the row shows ([`ModelRowLook`]); a click
//! goes to [`ModelPanelHost::panel_event`], and the pointer only lightens the row. The row is the shared one
//! (`model_panel_parts::model_row`), which the side chat and the Assistant page draw too.

use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::model_panel_parts::{RowParts, model_row_with_subtitle};
use nexus_desktop_ui::palette::Palette;
use nexus_session_types::code_picker::Row;
use nexus_session_types::event::SessionAgent;

use crate::host::ModelPanelHost;
use crate::panel_state::row_click;

/// How many models Pinned holds: one per digit, 1 to 9.
pub const PINNED_MAX: usize = 9;

/// The model panel's rows use the same policy for clicks, keys and shortcuts.
pub type LaunchRow = Row<SessionAgent>;

/// What a model row shows, as the window works it out.
pub struct ModelRowLook {
    /// The model's name.
    pub name: String,
    /// The agent that runs it, when the row is a plan's or an agent's.
    pub runs_by: Option<String>,
    /// The maker's mark.
    pub mark: Option<AnyElement>,
    /// The row is pinned.
    pub favorite: bool,
    /// The model the session runs, or the one the new session will.
    pub picked: bool,
}

/// The digit that picks a row while the search is empty: 0 on Auto, 1 to 9 on the pinned models.
pub fn digit_badge(digit: &str, palette: Palette) -> Div {
    div()
        .flex_none()
        .px(px(5.))
        .rounded(px(4.))
        .bg(palette.hover)
        .text_size(px(11.))
        .text_color(palette.muted)
        .child(digit.to_string())
}

/// The digit that picks the row at `ix`: pinned rows list only with an empty search, where the bare digit picks
/// (Mod+digit does too). Only the first [`PINNED_MAX`] have one.
pub fn row_shortcut(ix: usize, favorite: bool) -> Option<String> {
    favorite
        .then_some(ix)
        .filter(|ix| *ix < PINNED_MAX)
        .map(|ix| (ix + 1).to_string())
}

/// The row at `ix` of the panel's rows.
pub fn render_model_row<H: ModelPanelHost>(
    host: &H,
    ix: usize,
    look: ModelRowLook,
    palette: Palette,
    cx: &mut Context<H>,
) -> AnyElement {
    render_model_row_with_subtitle(host, ix, look, None, palette, cx)
}

pub fn render_model_row_with_subtitle<H: ModelPanelHost>(
    host: &H,
    ix: usize,
    look: ModelRowLook,
    subtitle: Option<String>,
    palette: Palette,
    cx: &mut Context<H>,
) -> AnyElement {
    let parts = RowParts {
        name: look.name,
        runs_by: look.runs_by,
        mark: look.mark,
        badge: row_shortcut(ix, look.favorite).map(|shortcut| digit_badge(&shortcut, palette).into_any_element()),
        picked: look.picked,
        cursor: ix == host.picker_cursor(cx),
    };
    model_row_with_subtitle(("launch-row", ix), parts, subtitle, palette)
        .debug_selector(move || format!("launch-row-{ix}"))
        .on_click(cx.listener(move |this: &mut H, event: &ClickEvent, window, cx| {
            this.panel_event(row_click(ix, event), window, cx)
        }))
        .into_any_element()
}

#[cfg(all(test, feature = "native"))]
#[path = "model_row_tests.rs"]
mod tests;
