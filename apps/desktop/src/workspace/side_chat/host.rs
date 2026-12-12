//! The workspace as its side chats' host (`nexus_desktop_side_chat::host::SideHost`).
use super::{SideChat, SideHost, Workspace};
use crate::code::CodeSession;
use crate::gateway::account::AccountGateway;
use crate::voice::mic::{Field, NoteLink};
use crate::voice::mic_view::{MicActions, MicLook};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::*;
use std::path::PathBuf;

impl SideHost for WeakEntity<Workspace> {
    fn alive(&self, _: &App) -> bool {
        self.upgrade().is_some()
    }

    fn mic(&self, chat: EntityId, field: Field, cx: &App) -> Option<(MicLook, Option<&'static str>)> {
        let workspace = self.upgrade()?;
        let workspace = workspace.read(cx);
        let state = &workspace.dictation;
        Some((
            state.look(Some(chat), field, state.side_menu_open(chat)),
            workspace.account_control_reason(),
        ))
    }

    fn mic_actions(&self, chat: WeakEntity<SideChat>, field: Field, input: Entity<TextareaState>) -> MicActions {
        super::super::mic_actions::side_actions(self.clone(), chat, field, input)
    }

    fn listening(&self, chat: EntityId, field: Field, cx: &App) -> bool {
        self.upgrade()
            .is_some_and(|workspace| workspace.read(cx).dictation.listening_in(Some(chat), field))
    }

    fn mic_note(&self, chat: EntityId, field: Field, cx: &App) -> Option<(SharedString, Option<NoteLink>)> {
        self.upgrade()?.read(cx).side_mic_note(chat, field)
    }

    fn follow_note_link(&self, link: NoteLink, cx: &mut App) {
        let _ = self.update(cx, |this, cx| this.follow_note_link(link, cx));
    }

    fn session_folder(&self, id: &str, cx: &App) -> Option<PathBuf> {
        self.upgrade()?.read(cx).session_folder(id)
    }

    fn mention_sessions<'a>(&self, cx: &'a App) -> Vec<(&'a CodeSession, &'a str)> {
        match self.upgrade() {
            Some(workspace) => workspace.read(cx).mention_sessions(),
            None => Vec::new(),
        }
    }

    fn pill_textarea(&self, textarea: Textarea) -> Textarea {
        Workspace::pill_textarea(textarea, self.clone())
    }

    fn account_gateway(&self, cx: &App) -> Option<AccountGateway> {
        self.upgrade()?.read(cx).session_account_gateway()
    }
}
