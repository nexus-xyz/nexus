//! Tab and Shift+Tab in the Code composer nest and lift a Markdown list item. The rules are
//! `nexus_workbench::markdown_indent`; this applies the edit to the text box.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{View, Workspace};

impl Workspace {
    /// Moves the list lines under the caret or selection one level. Returns true when it took the key,
    /// also when nothing could move, so the box does not insert a tab into the item.
    pub(super) fn indent_list_item(&mut self, outdent: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !matches!(self.view, View::Code(_) | View::NewCode) {
            return false;
        }
        let composer = self.composer.text.read(cx);
        let range = composer.selected_range();
        let at = if range.is_empty() {
            composer.cursor()..composer.cursor()
        } else {
            range
        };
        let Some(edit) =
            nexus_workbench::markdown_indent::markdown_indent(&composer.value(), at.start, at.end, outdent)
        else {
            return false;
        };
        if edit.range.is_empty() && edit.insert.is_empty() {
            return true;
        }
        self.composer.text.update(cx, |state, cx| {
            state.set_selected_range(edit.range, cx);
            state.replace(edit.insert, window, cx);
            state.set_selected_range(edit.selection, cx);
        });
        cx.notify();
        true
    }
}

#[cfg(test)]
#[path = "composer_indent_tests.rs"]
mod workspace_tests;
