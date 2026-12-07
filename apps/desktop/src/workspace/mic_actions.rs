//! Where each composer's and each message editor's mic presses go (`mic_view.rs`). The window has one dictation (`mic.rs`): a side chat that
//! dictates owns it until its pill folds away, and only its composer shows the pill, the microphone menu and the note.
//! The workspace's side of a side chat's dictation is in `side_chat/workspace.rs`.

use std::rc::Rc;

use gpui_kit::component::input::TextareaState;
use gpui_kit::*;

use super::Workspace;
use super::mic::Field;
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
        act(&workspace, |this, _, cx| this.open_mic_menu(Field::Composer, cx)),
        None,
    )
}

/// The mic of the editor in a sent message's place, in the session or the open Gateway chat, writing into `input`.
/// Its menu closes on the window's backdrop, as the composer's.
pub(super) fn edit_actions(workspace: WeakEntity<Workspace>, input: Entity<TextareaState>) -> MicActions {
    shared(
        &workspace,
        act(&workspace, move |this, window, cx| {
            this.toggle_edit_dictation(input.clone(), window, cx)
        }),
        act(&workspace, |this, _, cx| this.open_mic_menu(Field::Editor, cx)),
        None,
    )
}

/// The side chat `chat`'s mic in `field`, writing into `input` (its composer's, or its editor's). Its menu closes on a
/// press outside it.
pub(super) fn side_actions(
    workspace: WeakEntity<Workspace>,
    chat: WeakEntity<SideChat>,
    field: Field,
    input: Entity<TextareaState>,
) -> MicActions {
    let toggle = {
        let chat = chat.clone();
        act(&workspace, move |this, window, cx| {
            this.toggle_side_dictation(chat.clone(), field, input.clone(), window, cx)
        })
    };
    let open = act(&workspace, move |this, _, cx| {
        this.open_side_mic_menu(chat.clone(), field, cx)
    });
    let close = act(&workspace, |this, _, cx| this.close_side_mic_menu(cx));
    shared(&workspace, toggle, open, Some(close))
}
