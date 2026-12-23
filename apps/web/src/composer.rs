//! What the composer does beyond Desktop's field: Tab leaves it, Page Up and Page Down scroll the chat, and each chat
//! keeps its own unsent text, also through a page load.

use std::collections::HashMap;

use gpui_kit::component::input::{Position, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Entity, KeyBinding, Window, actions, div};

use crate::images::{Attached, Message};

actions!(composer, [NextControl, PreviousControl, PageUp, PageDown, Stop]);

const KEYS: &str = "Composer";

/// Tab leaves the message for the next control, as in any web page. The field alone would type a tab, and a person
/// with only a keyboard could never leave it. The field keeps Page Up and Page Down for itself too, where they do
/// nothing in a short message; `chat.rs` scrolls the chat with them. Escape stops the
/// answer (`queue.rs`).
pub fn bind_keys(cx: &mut App) {
    let field = Some("Composer > Input");
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, field),
        KeyBinding::new("shift-tab", PreviousControl, field),
        KeyBinding::new("pageup", PageUp, field),
        KeyBinding::new("pagedown", PageDown, field),
        KeyBinding::new("escape", Stop, field),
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

/// The unsent text and images of each chat. The field holds the open one's text.
#[derive(Default)]
pub struct Drafts {
    open: Chat,
    kept: HashMap<Chat, String>,
    /// Text for the open chat's field, from a message that did not go out.
    returned: String,
    /// Not kept over a page load: a tab's storage is too small for them.
    images: HashMap<Chat, Vec<Attached>>,
}

impl Drafts {
    /// Shows the unsent text of `chat` in `field`, and keeps the one of the chat that was open. A message that did not
    /// go out comes back over what the person typed since.
    pub fn open(&mut self, chat: &Chat, field: &Entity<TextareaState>, window: &mut Window, cx: &mut App) {
        let typed = field.read(cx).value().to_string();
        let next = if *chat == self.open {
            if self.returned.is_empty() {
                return;
            }
            typed
        } else {
            let before = std::mem::replace(&mut self.open, chat.clone());
            if let Some(left) = filled(join(std::mem::take(&mut self.returned), &typed)) {
                self.kept.insert(before, left);
            }
            self.kept.remove(chat).unwrap_or_default()
        };
        let next = join(std::mem::take(&mut self.returned), &next);
        let end = end_of(&next);
        field.update(cx, |field, cx| {
            field.set_value(next, window, cx);
            field.set_cursor_position(end, window, cx);
        });
    }

    /// The new chat got `id` with its first message. What is in the field now is for that chat.
    pub fn started(&mut self, id: &str) {
        if self.open.is_none() {
            self.open = Some(id.to_string());
            let images = self.images.remove(&None).unwrap_or_default();
            self.images.insert(self.open.clone(), images);
        }
    }

    pub fn images(&self, chat: &Chat) -> &[Attached] {
        self.images.get(chat).map_or(&[], Vec::as_slice)
    }

    pub fn attach(&mut self, chat: Chat, image: Attached) {
        self.images.entry(chat).or_default().push(image);
    }

    /// The person took image `id` out.
    pub fn detach(&mut self, chat: &Chat, id: u64) {
        if let Some(images) = self.images.get_mut(chat) {
            images.retain(|image| image.id() != id);
        }
    }

    /// The images of `chat`, which go out now.
    pub fn take_images(&mut self, chat: &Chat) -> Vec<Attached> {
        self.images.remove(chat).unwrap_or_default()
    }

    /// `message` did not go out: `chat`'s composer gets it back.
    pub fn give_back(&mut self, chat: Chat, Message { text, images }: Message) {
        self.images.entry(chat.clone()).or_default().splice(0..0, images);
        let kept = if chat == self.open {
            &mut self.returned
        } else {
            self.kept.entry(chat).or_default()
        };
        *kept = join(text, kept);
    }

    /// Every chat's unsent text as JSON, for the page's storage. `typed` is what the field holds. None: there is none.
    pub fn save(&self, typed: &str) -> Option<String> {
        let mut texts: HashMap<&str, String> = HashMap::new();
        for (chat, text) in &self.kept {
            texts.insert(name(chat), text.clone());
        }
        if let Some(open) = filled(join(self.returned.clone(), typed)) {
            texts.insert(name(&self.open), open);
        }
        (!texts.is_empty()).then(|| serde_json::json!(texts).to_string())
    }

    /// The unsent text a page kept before, such as the one that lost its sign-in. The new chat is open.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub fn restore(json: &str) -> Drafts {
        let mut kept: HashMap<Chat, String> = serde_json::from_str::<HashMap<String, String>>(json)
            .unwrap_or_default()
            .into_iter()
            .map(|(chat, text)| ((!chat.is_empty()).then_some(chat), text))
            .collect();
        Drafts {
            returned: kept.remove(&None).unwrap_or_default(),
            open: None,
            kept,
            images: HashMap::new(),
        }
    }
}

/// The position after the last character of `text`, where the person goes on.
pub fn end_of(text: &str) -> Position {
    Position {
        line: text.matches('\n').count() as u32,
        character: text.rsplit('\n').next().unwrap_or("").chars().count() as u32,
    }
}

/// The new chat's text is under the empty name.
fn name(chat: &Chat) -> &str {
    chat.as_deref().unwrap_or_default()
}

fn filled(text: String) -> Option<String> {
    (!text.trim().is_empty()).then_some(text)
}

/// `first`, an empty line, then `then`.
fn join(first: String, then: &str) -> String {
    match (first.trim().is_empty(), then.trim().is_empty()) {
        (true, _) => then.to_string(),
        (false, true) => first,
        (false, false) => format!("{first}\n\n{then}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsent_text_survives_a_page_load() {
        let mut drafts = Drafts::default();
        drafts.give_back(Some("cs_1".into()), "Second".to_owned().into());
        drafts.give_back(Some("cs_1".into()), "First".to_owned().into());
        drafts.give_back(None, "Did not go out".to_owned().into());
        let kept = drafts.save("typed since").expect("some text");
        let restored = Drafts::restore(&kept);
        assert_eq!(restored.returned, "Did not go out\n\ntyped since");
        assert_eq!(restored.kept[&Some("cs_1".into())], "First\n\nSecond");
        assert_eq!(Drafts::default().save("  "), None);
        assert!(Drafts::restore("not json").kept.is_empty());
    }
}
