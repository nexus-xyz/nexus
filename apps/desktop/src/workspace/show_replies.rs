//! Settings › Appearance › "Show replies": how an agent's reply appears while it writes it, paragraph by paragraph
//! (the default), when the reply is done, or word by word. Kept in `settings.json` (`replyStreaming`); the session
//! core applies it from the next piece of text on (`nexus_workbench::reply_stream`). The Appearance page draws it with
//! [`render`] and saves a pick with [`save`] (`settings_view.rs`).

use gpui_kit::*;
use nexus_desktop_core::settings::Settings;
use nexus_workbench::reply_stream::ReplyStreaming;

use crate::palette::Palette;

/// The anchor of the row's "Saved" tag and its failure line.
pub(super) const ANCHOR: &str = "show-replies";

/// The choice as last saved or read, so a frame never reads the file.
struct Picked(ReplyStreaming);

impl Global for Picked {}

/// Reads the saved choice once, at start, before the first window draws.
pub(crate) fn start(cx: &mut App) {
    cx.set_global(Picked(crate::desktop_settings::load().reply_streaming()));
}

fn picked(cx: &App) -> ReplyStreaming {
    cx.try_global::<Picked>().map(|picked| picked.0).unwrap_or_default()
}

/// Saves `mode` and keeps it as the choice shown: the settings as saved, or why nothing changed.
pub(super) fn save(mode: ReplyStreaming, cx: &mut App) -> Result<Settings, String> {
    let (settings, ()) = crate::desktop_settings::update(|settings| {
        settings.reply_streaming = Some(mode);
        Ok(())
    })?;
    cx.set_global(Picked(mode));
    Ok(settings)
}

/// The setting, as the last saved choice shows it (`nexus_desktop_settings::show_replies`).
pub(super) fn render<F: Fn(ReplyStreaming, &mut Window, &mut App) + 'static>(
    status: Option<Div>,
    failure: Option<SharedString>,
    palette: Palette,
    pick: F,
    cx: &App,
) -> impl IntoElement + use<F> {
    let locked = (!crate::desktop_settings::writable()).then_some(crate::desktop_settings::READ_ONLY);
    nexus_desktop_settings::show_replies::render(picked(cx), locked, status, failure, palette, pick)
}
