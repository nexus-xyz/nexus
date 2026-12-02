//! Dictation in the side chat's composer, as the session composer's: the same mic, microphone menu, listening pill
//! and note (`mic_view.rs`). The words go into this composer; the workspace keeps the one dictation (`mic_actions.rs`).
use super::*;
use crate::palette::Palette;
use crate::workspace::mic_actions::side_actions;
use crate::workspace::mic_view::{disabled_mic, render_mic};
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;

impl SideChat {
    /// The mic in the composer's toolbar, before Stop and Send. None until a workspace shows this side chat.
    pub(super) fn render_dictation(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let workspace = self.workspace.clone()?;
        let me = cx.entity_id();
        let (look, disabled) = {
            let workspace = workspace.upgrade()?;
            let workspace = workspace.read(cx);
            let state = &workspace.dictation;
            (
                state.look(state.owned_by(Some(me)), state.side_menu_open(me)),
                workspace.account_control_reason(),
            )
        };
        if let Some(reason) = disabled {
            return Some(disabled_mic(reason, p));
        }
        let actions = side_actions(workspace, cx.weak_entity(), self.input.clone());
        Some(render_mic(&look, &actions, p, cx))
    }

    /// Dictation's note (the privacy line, a refused microphone) over the composer while the dictation is this side
    /// chat's, with its link.
    pub(super) fn render_dictation_note(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let workspace = self.workspace.clone()?;
        let (note, link) = workspace.upgrade()?.read(cx).side_mic_note(cx.entity_id())?;
        Some(
            h_flex()
                .px(px(4.))
                .gap(px(6.))
                .flex_wrap()
                .text_size(px(12.))
                .text_color(p.muted)
                .child(note)
                .when_some(link, |line, link| {
                    line.child(
                        div()
                            .id("side-mic-note-link")
                            .text_color(p.foreground)
                            .underline()
                            .cursor_pointer()
                            .child(link.label())
                            .on_click(move |_, _, cx| {
                                let _ = workspace.update(cx, |this, cx| this.follow_note_link(link, cx));
                            }),
                    )
                })
                .into_any_element(),
        )
    }
}
