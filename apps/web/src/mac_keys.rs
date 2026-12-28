//! A Mac's editing keys. GPUI Kit picks its keys when it is compiled, and a browser build is never a Mac's: it has Ctrl
//! + C and no Cmd + C. So on a Mac or an iPad the app adds the keys Kit has on macOS (`input/base/state.rs`).
//!
//! Left out: Cmd + F, [ and ], which are the browser's own.

use gpui_kit::component::input::{
    Backspace, Copy, Cut, DeleteToBeginningOfLine, DeleteToEndOfLine, DeleteToNextWordEnd, DeleteToPreviousWordStart,
    MoveEnd, MoveHome, MoveLeft, MoveRight, MoveToEnd, MoveToNextWord, MoveToPreviousWord, MoveToStart, Paste, Redo,
    SelectAll, SelectToEnd, SelectToEndOfLine, SelectToNextWordEnd, SelectToPreviousWordStart, SelectToStart,
    SelectToStartOfLine, Undo,
};
use gpui_kit::{App, KeyBinding, OperatingSystem};

/// Binds the keys when the browser runs on a Mac or an iPad. After `gpui_kit::init`, whose keys they come before.
pub fn bind_for_host(cx: &mut App) {
    if matches!(cx.platform_info().os, OperatingSystem::Mac | OperatingSystem::Ios) {
        bind(cx);
    }
}

fn bind(cx: &mut App) {
    let field = Some("Input");
    cx.bind_keys([
        // What a drag selected in an answer, or anywhere in the window.
        KeyBinding::new("cmd-c", Copy, Some("Root")),
        KeyBinding::new("cmd-c", Copy, Some("TextView")),
        KeyBinding::new("cmd-a", SelectAll, Some("TextView")),
        KeyBinding::new("cmd-a", SelectAll, field),
        KeyBinding::new("cmd-c", Copy, field),
        KeyBinding::new("cmd-x", Cut, field),
        // For the menu, which names it. The browser makes the paste itself (`gpui_platform_web`, `is_paste_shortcut`).
        KeyBinding::new("cmd-v", Paste, field),
        KeyBinding::new("cmd-z", Undo, field),
        KeyBinding::new("cmd-shift-z", Redo, field),
        KeyBinding::new("cmd-left", MoveHome, field),
        KeyBinding::new("cmd-right", MoveEnd, field),
        KeyBinding::new("cmd-up", MoveToStart, field),
        KeyBinding::new("cmd-down", MoveToEnd, field),
        KeyBinding::new("alt-left", MoveToPreviousWord, field),
        KeyBinding::new("alt-right", MoveToNextWord, field),
        KeyBinding::new("cmd-shift-left", SelectToStartOfLine, field),
        KeyBinding::new("cmd-shift-right", SelectToEndOfLine, field),
        KeyBinding::new("cmd-shift-up", SelectToStart, field),
        KeyBinding::new("cmd-shift-down", SelectToEnd, field),
        KeyBinding::new("alt-shift-left", SelectToPreviousWordStart, field),
        KeyBinding::new("alt-shift-right", SelectToNextWordEnd, field),
        KeyBinding::new("cmd-backspace", DeleteToBeginningOfLine, field),
        KeyBinding::new("cmd-delete", DeleteToEndOfLine, field),
        KeyBinding::new("alt-backspace", DeleteToPreviousWordStart, field),
        KeyBinding::new("alt-delete", DeleteToNextWordEnd, field),
        // The Ctrl keys of every Mac text field. Without them Ctrl + A selects all, as on Windows.
        KeyBinding::new("ctrl-a", MoveHome, field),
        KeyBinding::new("ctrl-e", MoveEnd, field),
        KeyBinding::new("ctrl-b", MoveLeft, field),
        KeyBinding::new("ctrl-f", MoveRight, field),
        KeyBinding::new("ctrl-h", Backspace, field),
        KeyBinding::new("ctrl-k", DeleteToEndOfLine, field),
        KeyBinding::new("ctrl-backspace", Backspace, field),
    ]);
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::input::{Input, InputState};
    use gpui_kit::prelude::*;
    use gpui_kit::{Entity, Focusable, TestAppContext, Window, div};

    struct Field(Entity<InputState>);

    impl Render for Field {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div().size_full().child(Input::new(&self.0))
        }
    }

    #[gpui_kit::test]
    fn a_mac_edits_with_its_own_keys(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            super::bind(cx);
        });
        let mut field = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx));
            field = Some(input.clone());
            let view = cx.new(|_| Field(input));
            gpui_kit::base::Root::new(view, window, cx)
        });
        let field = field.expect("the window made the field");
        cx.update(|window, cx| {
            field.focus_handle(cx).focus(window, cx);
            window.draw(cx).clear(cx);
        });
        let text = |cx: &mut gpui_kit::VisualTestContext| field.read_with(cx, |field, _| field.value().to_string());

        cx.simulate_input("one two");
        cx.simulate_keystrokes("cmd-a cmd-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
            Some("one two")
        );
        cx.simulate_keystrokes("cmd-x");
        assert_eq!(text(cx), "");
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(text(cx), "one two");
        cx.simulate_keystrokes("cmd-right alt-backspace");
        assert_eq!(text(cx), "one ");
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("not ");
        assert_eq!(text(cx), "not one ", "Ctrl + A goes to the start of the line");
    }
}
