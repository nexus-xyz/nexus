//! Two small rules of the first session: an empty project's line, and when a chip's tooltip shows.

use gpui_kit::prelude::*;
use gpui_kit::{Div, SharedString, div, px};

use super::sidebar::{ROW, SESSION_INDENT};
use crate::i18n::tr;
use crate::palette::Palette;

/// What an empty project shows under its name: one line, as tall as a session's row, its words where a session's
/// title starts. The caller folds it from that height ([`ROW`]).
pub(super) fn empty_project_hint(palette: Palette) -> Div {
    div()
        .debug_selector(|| "empty-project-hint".into())
        .h(px(ROW))
        .flex()
        .items_center()
        .pl(px(SESSION_INDENT))
        .pr(px(8.))
        .child(
            div()
                .min_w(px(0.))
                .truncate()
                .text_xs()
                .text_color(palette.faint)
                .child(tr("No sessions yet")),
        )
}

/// A chip's tooltip, only while its menu is closed. An open menu covers the same details the tooltip would repeat.
pub(super) fn tip_while_closed(open: bool, tip: SharedString) -> Option<SharedString> {
    (!open).then_some(tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tooltip_waits_for_the_menu_to_close() {
        let tip = SharedString::from("Claude Code · Opus");
        assert_eq!(tip_while_closed(false, tip.clone()), Some(tip.clone()));
        assert_eq!(tip_while_closed(true, tip), None);
    }
}
