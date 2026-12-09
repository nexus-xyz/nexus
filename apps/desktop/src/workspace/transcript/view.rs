//! The open chat's transcript as a view of its own, cached where the transcript sits (`transcript.rs`), as a Code
//! session's is (`code_view/transcript_view.rs`).
//!
//! It draws again when the Workspace changes, and when the main area is told to draw again on its own
//! (`Workspace::notify_main`), as for a streamed answer. A caret blink in the composer leaves it be.
//!
//! The list's items draw through this view too (`render_item`). Next step: the chat's entries (`OpenChat`) move into
//! this entity, so a row reads its entry here. Until then each item draws through the Workspace, as the pane before
//! it did (`pane.rs`).

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::Workspace;
#[cfg(test)]
use super::super::pane::Region;
use super::super::pane::redraw_when_followed;
use crate::palette::Palette;

pub(in crate::workspace) struct ChatTranscript {
    workspace: WeakEntity<Workspace>,
    /// Any change to the Workspace may change what the transcript shows (a message, the theme, the find bar).
    _workspace_changed: Subscription,
    /// The main area told to draw again on its own, as for a streamed answer.
    _center_changed: Subscription,
}

impl ChatTranscript {
    pub(in crate::workspace) fn new<T: 'static>(
        workspace: &Entity<Workspace>,
        center: &Entity<T>,
        cx: &mut Context<Self>,
    ) -> ChatTranscript {
        ChatTranscript {
            workspace: workspace.downgrade(),
            _workspace_changed: cx.observe(workspace, |_, _, cx| cx.notify()),
            _center_changed: cx.observe(center, |_, _, cx| cx.notify()),
        }
    }
}

impl ChatTranscript {
    /// The list's item `ix`: a message, or the tail after the last one (`Workspace::render_chat_item`).
    fn render_item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        workspace.update(cx, |workspace, cx| {
            let palette = Palette::for_choice(workspace.theme, window.appearance());
            workspace.render_chat_item(ix, palette, cx)
        })
    }
}

impl Render for ChatTranscript {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        #[cfg(test)]
        super::super::pane::drawn::record(Region::ChatTranscript);
        crate::measure::renders::chat();
        // The list draws its items as they scroll in, through this view.
        let item = cx.processor(|this: &mut Self, ix: usize, window, cx| this.render_item(ix, window, cx));
        workspace.update(cx, |workspace, cx| {
            let palette = Palette::for_choice(workspace.theme, window.appearance());
            // A column the size of the view, so the transcript's `flex_1` fills it.
            v_flex()
                .size_full()
                .child(workspace.render_chat_scroll(item, palette, cx))
                .child(redraw_when_followed(&workspace.chat_list.list))
                .into_any_element()
        })
    }
}
