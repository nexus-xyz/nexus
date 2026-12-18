//! Two small words-and-state rules of the first session, kept as plain functions so each has a test.

use gpui_kit::SharedString;

use crate::i18n::tr;

/// What an empty project says under its name. The "+" that starts a session shows only when the pointer is on the
/// folder's row, and not on every folder. The visible "+" beside "Projects" adds a folder, so the line never says only "+".
pub(super) fn empty_project_hint(has_plus: bool) -> SharedString {
    if has_plus {
        tr("No sessions yet. Point at this folder and click + to start one.")
    } else {
        tr("No sessions yet. Use New session at the top to start one.")
    }
}

/// How tall the empty-folder hint's row is. The hint wraps in the narrow sidebar, and its folding frame has a fixed
/// height, so a hint taller than one row ran into the row below it. About 30 characters fit a line at the hint's size,
/// a line is 16 px, the note pads 6 px above and below, and 4 px keep it off the next row. Never less than one row.
pub(super) fn empty_project_hint_height(hint: &str, row: f32) -> f32 {
    const CHARS_PER_LINE: usize = 30;
    let lines = hint.chars().count().div_ceil(CHARS_PER_LINE).max(1);
    (12. + 16. * lines as f32 + 4.).max(row)
}

/// A chip's tooltip, only while its menu is closed. An open menu covers the same details the tooltip would repeat.
pub(super) fn tip_while_closed(open: bool, tip: SharedString) -> Option<SharedString> {
    (!open).then_some(tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_folder_names_the_control_that_starts_a_session_in_it() {
        let with_plus = empty_project_hint(true);
        assert!(with_plus.contains("Point at this folder") && with_plus.contains('+'));
        let without = empty_project_hint(false);
        assert!(without.contains("New session") && !without.contains('+'));
    }

    #[test]
    fn the_empty_folder_row_is_as_tall_as_its_wrapped_hint() {
        let row = 32.;
        for plus in [true, false] {
            let hint = empty_project_hint(plus);
            assert!(hint.chars().count() > 30, "the hint wraps in the sidebar: {hint}");
            assert!(
                empty_project_hint_height(&hint, row) >= 12. + 2. * 16.,
                "two lines and their padding fit: {hint}"
            );
        }
        assert_eq!(
            empty_project_hint_height("Short.", row),
            row,
            "a one-line hint keeps the row height"
        );
    }

    #[test]
    fn a_tooltip_waits_for_the_menu_to_close() {
        let tip = SharedString::from("Claude Code · Opus");
        assert_eq!(tip_while_closed(false, tip.clone()), Some(tip.clone()));
        assert_eq!(tip_while_closed(true, tip), None);
    }
}
