//! Settings › Appearance › "Show replies": how an agent's reply appears while it writes it, paragraph by paragraph
//! (the default), when the reply is done, or word by word.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tokens;
use nexus_session_types::reply_reveal::ReplyStreaming;

use crate::kit;

/// The setting: its name and line, then each choice with its one-line description. `pick` runs for a choice not
/// already picked; `locked` is why it cannot change here, `status` the row's "Saved" tag and `failure` why the last
/// change was not kept.
pub fn render<F: Fn(ReplyStreaming, &mut Window, &mut App) + 'static>(
    current: ReplyStreaming,
    locked: Option<&'static str>,
    status: Option<Div>,
    failure: Option<SharedString>,
    palette: Palette,
    pick: F,
) -> impl IntoElement + use<F> {
    let pick = std::rc::Rc::new(pick);
    let choices = ReplyStreaming::ALL.into_iter().map(|mode| {
        let on = mode == current;
        let pick = pick.clone();
        h_flex()
            .id(SharedString::from(format!("show-replies-{mode:?}")))
            .debug_selector(move || format!("show-replies-{mode:?}"))
            .items_start()
            .gap(px(10.))
            .py(px(4.))
            .child(kit::radio(on, palette).mt(px(2.)))
            .child(
                v_flex()
                    .min_w(px(0.))
                    .gap(px(1.))
                    .child(div().text_size(px(13.)).child(tr(mode.label())))
                    .child(kit::note(tr(mode.detail()), palette)),
            )
            .when(locked.is_none(), |row| {
                focusable(row.rounded(px(tokens::radius::INLINE)), palette)
            })
            .when(locked.is_none() && !on, |row| {
                row.cursor_pointer()
                    .on_click(move |_, window, cx| pick(mode, window, cx))
            })
    });
    v_flex()
        .pt(px(14.))
        .gap(px(6.))
        .child(
            h_flex()
                .gap(px(16.))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(div().text_size(px(13.)).child(tr("Show replies")))
                        .child(kit::note(
                            tr("How an agent's reply appears while it writes it."),
                            palette,
                        )),
                )
                .children(status),
        )
        .child(v_flex().children(choices))
        .children(locked.map(|why| kit::note(why, palette)))
        .children(failure.map(|why| kit::error_line(why, palette).mt(px(6.))))
}
