//! The open chat's transcript as a view of its own, cached where the transcript sits (`transcript.rs`), as a Code
//! session's is (`code_view/transcript_view.rs`).
//!
//! It draws again when the Workspace changes, when the open chat's entries change (a streamed token among them), and
//! when the main area is told to draw again on its own (`Workspace::notify_main`). A caret blink in the composer leaves
//! it be.
//!
//! It keeps the chat's list in step with the entries before it draws (`Workspace::sync_chat_list`). The list's items
//! draw through this view too (`render_item`). The chat's entries are an entity of their own
//! (`ChatEntries`, `open_chat.rs`): this view holds it while it draws, so a row reads its entry here and builds its
//! views with the same context. The rows still draw through the Workspace, as the pane before it did (`pane.rs`).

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
    /// An entry came, went or changed (`OpenChat`'s methods notify the entries).
    _entries_changed: Subscription,
    /// The streaming answer's text view, which tells this view when a streamed token's text is parsed: the token
    /// itself does not tell the entries (`Message::only_appends_to`). Its row may be out of view, where its own draw
    /// would not reach this one, and the list must still measure it again.
    streaming_answer: Option<(EntityId, Subscription)>,
}

impl ChatTranscript {
    pub(in crate::workspace) fn new<T: 'static>(
        workspace: &Entity<Workspace>,
        center: &Entity<T>,
        entries: &Entity<super::super::open_chat::ChatEntries>,
        cx: &mut Context<Self>,
    ) -> ChatTranscript {
        let mut transcript = ChatTranscript {
            workspace: workspace.downgrade(),
            _workspace_changed: cx.observe(workspace, |_, _, cx| cx.notify()),
            _center_changed: cx.observe(center, |_, _, cx| cx.notify()),
            _entries_changed: cx.observe(entries, |this, entries, cx| {
                this.follow_streaming_answer(&entries, cx);
                cx.notify();
            }),
            streaming_answer: None,
        };
        transcript.follow_streaming_answer(entries, cx);
        transcript
    }

    #[cfg(test)]
    pub(in crate::workspace) fn follows_answer(&self) -> bool {
        self.streaming_answer.is_some()
    }

    /// Observe the last entry's answer while it streams, and nothing once it ends.
    fn follow_streaming_answer(
        &mut self,
        entries: &Entity<super::super::open_chat::ChatEntries>,
        cx: &mut Context<Self>,
    ) {
        let answer = entries
            .read(cx)
            .list()
            .last()
            .filter(|entry| entry.streaming)
            .and_then(|entry| entry.answer.clone());
        let id = answer.as_ref().map(|answer| answer.entity_id());
        if self.streaming_answer.as_ref().map(|(id, _)| *id) == id {
            return;
        }
        self.streaming_answer = answer.map(|answer| {
            let id = answer.entity_id();
            (id, cx.observe(&answer, |_, _, cx| cx.notify()))
        });
    }
}

impl ChatTranscript {
    /// The list's item `ix`: a message, or the tail after the last one (`Workspace::render_chat_item`).
    fn render_item(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        // The entries are held for the draw, so a row reads its entry here and not through the Workspace.
        let entries = workspace.read(cx).open_chat.entries_entity().clone();
        entries.update(cx, |entries, cx| {
            workspace.update(cx, |workspace, cx| {
                let palette = Palette::for_choice(workspace.theme, window.appearance());
                workspace.render_chat_item(ix, entries.list(), palette, window, cx)
            })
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
        let _timed = crate::measure::renders::chat();
        // The list draws its items as they scroll in, through this view.
        let item = cx.processor(|this: &mut Self, ix: usize, window, cx| this.render_item(ix, window, cx));
        // The list follows the entries before it draws them, here and not in the main area's draw, so a change that
        // draws only this view keeps the list in step. The entries are not held yet.
        workspace.update(cx, |workspace, cx| workspace.sync_chat_list(cx));
        let entries = workspace.read(cx).open_chat.entries_entity().clone();
        entries.update(cx, |entries, cx| {
            workspace.update(cx, |workspace, cx| {
                let palette = Palette::for_choice(workspace.theme, window.appearance());
                // A column the size of the view, so the transcript's `flex_1` fills it.
                v_flex()
                    .size_full()
                    .child(workspace.render_chat_scroll(entries.list(), item, palette, cx))
                    .child(redraw_when_followed(&workspace.chat_list.list))
                    .into_any_element()
            })
        })
    }
}
