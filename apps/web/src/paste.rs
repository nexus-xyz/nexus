//! Paste from the composer's menu, of text and of images (`images.rs`). A page may read the clipboard only with the person's leave, so the browser can refuse.
//! The field alone would then do nothing. Ctrl or Cmd + V needs no leave: the browser itself hands over the text.

use gpui_kit::component::input::Paste;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClipboardItem, ClipboardReadError, Context, Div, IntoElement, OperatingSystem, SharedString, Window, div, px,
};
use nexus_desktop_ui::composer_parts::composer_tray;
use nexus_desktop_ui::palette::Palette;

use crate::app::NexusWeb;

/// How this computer pastes without the menu. A phone has no such key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keys {
    Control,
    Command,
    None,
}

/// What the app says when the browser gave it no text.
fn sentence(error: &ClipboardReadError, keys: Keys) -> &'static str {
    match (error, keys) {
        (ClipboardReadError::UnsupportedContent, _) => "Nexus can't paste what is on the clipboard.",
        (_, Keys::Control) => "Your browser didn't let Nexus read the clipboard. Press Ctrl+V to paste.",
        (_, Keys::Command) => "Your browser didn't let Nexus read the clipboard. Press ⌘V to paste.",
        (_, Keys::None) => {
            "Your browser didn't let Nexus read the clipboard. Allow it for this site, then paste again."
        }
    }
}

/// The keys of the computer the page is on, as GPUI tells its system.
fn keys(os: OperatingSystem) -> Keys {
    match os {
        OperatingSystem::Mac => Keys::Command,
        OperatingSystem::Ios | OperatingSystem::Android => Keys::None,
        _ => Keys::Control,
    }
}

/// What to say when the browser gave no text, on this computer.
pub fn refusal(error: &ClipboardReadError, cx: &App) -> &'static str {
    log::warn!("paste: {error}");
    sentence(error, keys(cx.platform_info().os))
}

impl NexusWeb {
    /// Takes the menu's Paste before the field does. The keys' paste never comes this way.
    pub(crate) fn takes_paste(composer: Div, cx: &mut Context<Self>) -> Div {
        composer.capture_action(cx.listener(|this, _: &Paste, window, cx| {
            // A computer whose clipboard answers at once has no browser to ask: the field pastes by itself.
            if cx.read_from_clipboard().is_none() {
                cx.stop_propagation();
                this.paste(window, cx);
            }
        }))
    }

    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paste_note = None;
        // Starts here, inside the press: the browser refuses a read that comes later.
        let read = cx.read_from_clipboard_async();
        let chat = self.open().id.clone();
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            this.update_in(cx, |this, window, cx| {
                // The browser may ask the person first. The text belongs to the chat they pasted in.
                if this.open().id == chat {
                    this.pasted(read, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn pasted(
        &mut self,
        read: Result<Option<ClipboardItem>, ClipboardReadError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match read {
            Ok(item) => {
                let Some(item) = item else { return };
                let text = item.text().filter(|text| !text.is_empty());
                self.attach(crate::images::on_clipboard(&item), text.is_some(), window, cx);
                if let Some(text) = text {
                    self.composer.update(cx, |field, cx| field.replace(text, window, cx));
                }
            }
            Err(error) => {
                self.paste_note = Some(refusal(&error, cx).into());
            }
        }
        cx.notify();
    }
}

/// The sentence, in the tray over the composer's box. It goes when the text changes or another chat opens.
pub fn note(text: SharedString, palette: Palette) -> impl IntoElement {
    composer_tray(false, palette).child(
        div()
            .relative()
            .debug_selector(|| "paste-note".into())
            .px(px(12.))
            .pt(px(8.))
            .pb(px(4.))
            .text_sm()
            .text_color(palette.muted)
            .child(text),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_names_the_way_that_works() {
        let refused = ClipboardReadError::Denied("NotAllowedError".into());
        let way = |os| sentence(&refused, keys(os));
        assert!(way(OperatingSystem::Windows).ends_with("Press Ctrl+V to paste."));
        assert!(way(OperatingSystem::Mac).ends_with("Press ⌘V to paste."));
        assert!(way(OperatingSystem::Ios).ends_with("Allow it for this site, then paste again."));
    }
}
