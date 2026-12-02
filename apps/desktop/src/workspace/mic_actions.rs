//! Where each composer's mic presses go (`mic_view.rs`), and dictation into a side chat's composer. The window has one
//! dictation (`mic.rs`): a side chat that dictates owns it until its pill folds away, and only its composer shows the
//! pill, the microphone menu and the note.

use std::rc::Rc;

use gpui_kit::component::input::TextareaState;
use gpui_kit::*;

use super::Workspace;
use super::mic::NoteLink;
use super::mic_view::{Act, MicActions};
use super::side_chat::SideChat;

/// A press that updates the workspace, while it is still there.
fn act(
    workspace: &WeakEntity<Workspace>,
    f: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> Act {
    let workspace = workspace.clone();
    Rc::new(move |window, cx| {
        let _ = workspace.update(cx, |this, cx| f(this, window, cx));
    })
}

fn shared(workspace: &WeakEntity<Workspace>, toggle: Act, open_menu: Act, close_menu: Option<Act>) -> MicActions {
    let choose = workspace.clone();
    MicActions {
        toggle,
        stop: act(workspace, |this, _, cx| this.stop_dictation(cx)),
        open_menu,
        close_menu,
        choose: Rc::new(move |choice, _, cx| {
            let _ = choose.update(cx, |this, cx| this.choose_microphone(choice, cx));
        }),
        sound_settings: act(workspace, |this, _, cx| this.open_sound_settings(cx)),
    }
}

/// The session composer's mic. Its menu closes on the window's backdrop.
pub(super) fn composer_actions(workspace: WeakEntity<Workspace>) -> MicActions {
    shared(
        &workspace,
        act(&workspace, |this, window, cx| this.toggle_dictation(window, cx)),
        act(&workspace, |this, _, cx| this.open_mic_menu(cx)),
        None,
    )
}

/// The side chat `chat`'s mic, writing into its composer `input`. Its menu closes on a press outside it.
pub(super) fn side_actions(
    workspace: WeakEntity<Workspace>,
    chat: WeakEntity<SideChat>,
    input: Entity<TextareaState>,
) -> MicActions {
    let toggle = {
        let chat = chat.clone();
        act(&workspace, move |this, window, cx| {
            this.toggle_side_dictation(chat.clone(), input.clone(), window, cx)
        })
    };
    let open = act(&workspace, move |this, _, cx| this.open_side_mic_menu(chat.clone(), cx));
    let close = act(&workspace, |this, _, cx| this.close_side_mic_menu(cx));
    shared(&workspace, toggle, open, Some(close))
}

impl Workspace {
    /// Draw the side chat that dictates again: its pill, timer and note follow the dictation.
    pub(super) fn notify_dictating_side(&self, cx: &mut Context<Self>) {
        if let Some(chat) = self.dictation.side.as_ref().and_then(WeakEntity::upgrade) {
            chat.update(cx, |_, cx| cx.notify());
        }
    }

    /// Dictation's note for the session composer: none while a side chat dictates, as it shows there.
    pub(super) fn composer_mic_note(&self) -> Option<SharedString> {
        self.mic_note.clone().filter(|_| self.dictation.owned_by(None))
    }

    /// Dictation's note and its link for the side chat `chat`, while the dictation is its.
    pub(super) fn side_mic_note(&self, chat: EntityId) -> Option<(SharedString, Option<NoteLink>)> {
        let note = self.mic_note.clone().filter(|_| self.dictation.owned_by(Some(chat)))?;
        Some((note, self.dictation.link))
    }

    /// The side chat's mic: stop its dictation, or start one into its composer (another composer's ends first).
    pub(super) fn toggle_side_dictation(
        &mut self,
        chat: WeakEntity<SideChat>,
        input: Entity<TextareaState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dictation.busy() && self.dictation.owned_by(Some(chat.entity_id())) {
            self.stop_dictation(cx);
            return;
        }
        self.close_side_mic_menu(cx);
        self.start_dictation_into(Some(input), window, cx);
        self.dictation.side = Some(chat);
        self.notify_dictating_side(cx);
    }

    /// The side chat `chat` sent or closed: its dictation ends, keeping what is already in its composer.
    pub(super) fn end_side_dictation(&mut self, chat: EntityId, cx: &mut Context<Self>) {
        if self.dictation.side_menu_open(chat) {
            self.close_side_mic_menu(cx);
        }
        if !self.dictation.owned_by(Some(chat)) {
            return;
        }
        if let Some(mut handle) = self.dictation.handle.take() {
            handle.cancel();
        }
        if self.dictation.busy() {
            self.dictation.mic = super::mic::Mic::Idle;
        }
        self.mic_note = None;
        self.notify_dictating_side(cx);
        self.dictation.side = None;
        self.dictation.target = None;
        cx.notify();
    }

    /// Open the side chat `chat`'s microphone menu, and read the microphones for it.
    pub(super) fn open_side_mic_menu(&mut self, chat: WeakEntity<SideChat>, cx: &mut Context<Self>) {
        if self.dictation.busy() {
            return;
        }
        self.close_mic_menu();
        self.close_side_mic_menu(cx);
        if let Some(entity) = chat.upgrade() {
            entity.update(cx, |_, cx| cx.notify());
        }
        self.dictation.side_menu = Some(chat);
        self.list_microphones(cx);
        cx.notify();
    }

    pub(super) fn close_side_mic_menu(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.dictation.side_menu.take() else {
            return;
        };
        self.dictation._listing = None;
        if let Some(chat) = chat.upgrade() {
            chat.update(cx, |_, cx| cx.notify());
        }
    }
}
