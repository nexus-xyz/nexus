//! Dictation in the side chat's composer and in its message editor, as the session's: the same mic, microphone menu,
//! listening pill and note (`mic_view.rs`). The words go into that field; the workspace keeps the one dictation
//! (`workspace.rs`).
use super::*;
use crate::palette::Palette;
use crate::workspace::message_editor;
use crate::workspace::mic::Field;
use crate::workspace::mic_actions::side_actions;
use crate::workspace::mic_view::{disabled_mic, render_mic};
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;

impl SideChat {
    /// The mic in the composer's toolbar, before Stop and Send. None until a workspace shows this side chat.
    pub(super) fn render_dictation(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.render_mic_in(Field::Composer, self.input.clone(), p, cx)
    }

    /// Dictation in the editor in a message's place, writing into `input`: its mic before Esc, Cancel and Send, and
    /// dictation's note while the editor dictates. None until a workspace shows this side chat.
    pub(super) fn render_edit_dictation(
        &self,
        input: &Entity<TextareaState>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Option<message_editor::Dictation> {
        let mic = self.render_mic_in(Field::Editor, input.clone(), p, cx)?;
        let note = self
            .dictation_note(Field::Editor, p, cx)
            .map(|(note, link)| message_editor::note_line(note, link, p));
        Some(message_editor::Dictation { mic, note })
    }

    /// Esc in the editor: stop its dictation while it dictates, else cancel the edit. The workspace stops it from its
    /// subscription, after this update: stopping redraws this side chat, which can't be updated while it already is.
    pub(super) fn editor_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let me = cx.entity_id();
        let dictating = self
            .workspace
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some_and(|workspace| workspace.read(cx).dictation.listening_in(Some(me), Field::Editor));
        match message_editor::escape(dictating) {
            message_editor::Escape::StopDictation => cx.emit(SideEvent::StopEditDictation),
            message_editor::Escape::Cancel => self.cancel_edit(window, cx),
        }
    }

    /// The mic of `field`, writing into `input`.
    fn render_mic_in(
        &self,
        field: Field,
        input: Entity<TextareaState>,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let workspace = self.workspace.clone()?;
        let me = cx.entity_id();
        let (look, disabled) = {
            let workspace = workspace.upgrade()?;
            let workspace = workspace.read(cx);
            let state = &workspace.dictation;
            (
                state.look(Some(me), field, state.side_menu_open(me)),
                workspace.account_control_reason(),
            )
        };
        if let Some(reason) = disabled {
            return Some(disabled_mic(reason, p));
        }
        let actions = side_actions(workspace, cx.weak_entity(), field, input);
        Some(render_mic(&look, &actions, p, cx))
    }

    /// Dictation's note (the privacy line, a refused microphone) over the composer while the composer dictates, with
    /// its link.
    pub(super) fn render_dictation_note(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (note, link) = self.dictation_note(Field::Composer, p, cx)?;
        Some(
            h_flex()
                .px(px(4.))
                .gap(px(6.))
                .flex_wrap()
                .text_size(px(12.))
                .text_color(p.muted)
                .child(note)
                .children(link)
                .into_any_element(),
        )
    }

    /// Dictation's note while `field` dictates, and the link that follows it.
    fn dictation_note(
        &self,
        field: Field,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> Option<(SharedString, Option<AnyElement>)> {
        let workspace = self.workspace.clone()?;
        let (note, link) = workspace.upgrade()?.read(cx).side_mic_note(cx.entity_id(), field)?;
        let link = link.map(|link| {
            div()
                .id("side-mic-note-link")
                .text_color(p.foreground)
                .underline()
                .cursor_pointer()
                .child(link.label())
                .on_click(move |_, _, cx| {
                    let _ = workspace.update(cx, |this, cx| this.follow_note_link(link, cx));
                })
                .into_any_element()
        });
        Some((note, link))
    }
}
