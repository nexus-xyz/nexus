//! What the composer does beyond Desktop's field: Tab leaves it, Page Up and Page Down scroll the chat, and each chat
//! keeps its own unsent text while the page is open.

use std::collections::HashMap;

use gpui_kit::component::input::TextareaState;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Entity, KeyBinding, Window, actions, div};

actions!(composer, [NextControl, PreviousControl, PageUp, PageDown]);

const KEYS: &str = "Composer";

/// Tab leaves the message for the next control, as in any web page. The field alone would type a tab, and a person
/// with only a keyboard could never leave it. The field keeps Page Up and Page Down for itself too, where they do
/// nothing in a short message; `chat.rs` scrolls the chat with them.
pub fn bind_keys(cx: &mut App) {
    let field = Some("Composer > Input");
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, field),
        KeyBinding::new("shift-tab", PreviousControl, field),
        KeyBinding::new("pageup", PageUp, field),
        KeyBinding::new("pagedown", PageDown, field),
    ]);
}

/// The composer's place, where [`bind_keys`]'s keys work.
pub fn keys() -> Div {
    div()
        .key_context(KEYS)
        .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
        .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
}

/// A chat's id. None: the new chat.
type Chat = Option<String>;

/// The unsent text of each chat but the open one, whose text the field holds.
#[derive(Default)]
pub struct Drafts {
    open: Chat,
    kept: HashMap<Chat, String>,
}

impl Drafts {
    /// Shows the unsent text of `chat` in `field`, and keeps the one of the chat that was open.
    pub fn open(&mut self, chat: &Chat, field: &Entity<TextareaState>, window: &mut Window, cx: &mut App) {
        if *chat == self.open {
            return;
        }
        let left = field.read(cx).value().to_string();
        let before = std::mem::replace(&mut self.open, chat.clone());
        if !left.is_empty() {
            self.kept.insert(before, left);
        }
        let next = self.kept.remove(chat).unwrap_or_default();
        field.update(cx, |field, cx| field.set_value(next, window, cx));
    }

    /// The new chat got `id` with its first message. What is in the field now is for that chat.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub fn started(&mut self, id: &str) {
        if self.open.is_none() {
            self.open = Some(id.to_string());
        }
    }
}
