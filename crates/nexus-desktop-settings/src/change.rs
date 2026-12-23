//! What happened to a change of a setting, said beside its control.

use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::glyph;
use nexus_desktop_ui::palette::Palette;
use web_time::Instant;

/// How long "Saved" stays beside a control.
pub const SAVED_FOR: Duration = Duration::from_secs(2);

/// What happened to a change, beside its control.
#[derive(Debug, Clone, PartialEq)]
pub enum RowStatus {
    Saving,
    Saved(Instant),
    /// It was not kept. The control shows the saved value again; the text says why.
    Failed(SharedString),
}

impl RowStatus {
    /// "Saving…" or "Saved" beside a control, while either holds.
    pub fn tag(&self, palette: Palette) -> Option<Div> {
        let text = match self {
            RowStatus::Saving => "Saving…",
            RowStatus::Saved(_) => "Saved",
            RowStatus::Failed(_) => return None,
        };
        Some(
            h_flex()
                .flex_none()
                .gap(px(4.))
                .text_size(px(12.))
                .text_color(palette.faint)
                .when(text == "Saved", |tag| tag.child(glyph(Lucide::Check, palette.faint)))
                .child(text),
        )
    }

    /// Why a change was not kept, under its control.
    pub fn failure(&self) -> Option<SharedString> {
        match self {
            RowStatus::Failed(why) => Some(why.clone()),
            _ => None,
        }
    }
}
