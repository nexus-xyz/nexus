//! Dictation in the composer, as the Nexus app's (`ui/src/components/nexus-ui/dictation/mic-button.tsx`,
//! `kit/src/dictation.ts`): the mic button grows into a pill while it listens, with a blinking dot, the voice's level
//! as bars, a timer and a stop button. The words go in where the caret was, live, and stay in the composer to read
//! over before sending. Gateway's voice token says where to stream ([`crate::dictation`]). The side chat's composer
//! dictates through the same state (`mic_actions.rs`); both draw it with `mic_view.rs`.

use crate::workspace::overlay::{Overlay, OverlaySlot};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui_kit::component::input::{Position, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::side_chat::SideChat;
use crate::dictation::{DictationEvent, compose};
use crate::microphones::{Choice, Microphones};
use crate::palette::Palette;

/// The bars in the pill.
pub(super) const BARS: usize = 22;
/// Said once per device, the first time the person dictates, so they know where their voice goes.
const PRIVACY: &str = "While you dictate, your voice goes to our speech-to-text provider. It keeps no audio.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mic {
    Idle,
    /// Asked for the token and the microphone; nothing heard yet.
    Starting,
    Listening,
    /// The microphone or the service said no; the button shows it until the next try.
    Refused,
}

/// Which of a conversation's fields dictates: its composer (with the reply box over a passage), or the editor in a sent
/// message's place (`message_editor.rs`). The session and a side chat each have both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Composer,
    Editor,
}

/// A dictation's state in the window.
pub(super) struct MicState {
    pub mic: Mic,
    pub id: u64,
    pub handle: Option<crate::dictation::Dictation>,
    pub levels: VecDeque<f32>,
    pub started: Option<Instant>,
    /// The composer's text on either side of the caret when dictation began.
    pub before: String,
    pub after: String,
    /// The composer's text as dictation last set it. After a stop, late words land only while it is unchanged.
    pub last: String,
    /// Whether the note was shown alongside a dictation that started, in this run or on this device before. Read from
    /// disk once, at the first dictation.
    pub told_privacy: Option<bool>,
    pub _tick: Option<Task<()>>,
    /// The system's microphones, read each time the menu opens; None while they are read.
    pub microphones: Option<Microphones>,
    /// The chosen microphone, as saved on this computer; None for the system default.
    pub choice: Option<Choice>,
    /// What the note under the composer offers after its words, while the note is dictation's.
    pub link: Option<NoteLink>,
    pub _listing: Option<Task<()>>,
    /// Where the words go when not in the composer: a stacked reply's box (`stacked_replies.rs`), or a side chat's
    /// composer.
    pub target: Option<Entity<TextareaState>>,
    /// The side chat whose composer dictates, while the dictation is its: its composer shows the pill and the note.
    pub side: Option<WeakEntity<SideChat>>,
    /// The field that dictates, in the session or in the side chat `side`.
    pub field: Field,
    /// The side chat whose microphone menu is open.
    pub side_menu: Option<WeakEntity<SideChat>>,
    /// The field whose microphone menu is open, while one is (the session's `Overlay::MicMenu`, or `side_menu`).
    pub menu_field: Field,
}

/// The action a dictation note ends with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoteLink {
    /// Open the microphone menu: no microphone, or the chosen one is not connected.
    Choose,
    /// Open the system's microphone permission (or, on Linux, its sound settings): the microphone was refused.
    Privacy,
}

impl NoteLink {
    pub(super) fn label(self) -> &'static str {
        match self {
            NoteLink::Choose => "Choose a microphone",
            NoteLink::Privacy => "Open System Settings",
        }
    }
}

/// The note when the chosen microphone is not connected and dictation uses the default.
fn fell_back_note(wanted: &str, using: Option<&str>) -> String {
    format!(
        "{wanted} isn't connected. Using {}.",
        using.unwrap_or("the system default")
    )
}

/// The link a dictation problem's note offers.
fn problem_link(problem: crate::dictation::Problem) -> Option<NoteLink> {
    use crate::dictation::Problem;
    match problem {
        Problem::NoMicrophone => Some(NoteLink::Choose),
        Problem::Denied => Some(NoteLink::Privacy),
        Problem::Unavailable | Problem::Failed => None,
    }
}

impl MicState {
    pub fn new() -> MicState {
        MicState {
            mic: Mic::Idle,
            id: 0,
            handle: None,
            levels: VecDeque::from(vec![0.; BARS]),
            started: None,
            before: String::new(),
            after: String::new(),
            last: String::new(),
            told_privacy: None,
            _tick: None,
            microphones: None,
            choice: crate::paths::dictation_microphone(),
            link: None,
            _listing: None,
            target: None,
            side: None,
            field: Field::Composer,
            side_menu: None,
            menu_field: Field::Composer,
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self.mic, Mic::Starting | Mic::Listening)
    }

    /// Whether the dictation is the side chat `chat`'s, or with None, the session's (its composer, reply box or editor).
    pub(super) fn owned_by(&self, chat: Option<EntityId>) -> bool {
        self.side.as_ref().map(|side| side.entity_id()) == chat
    }

    /// Whether the dictation is `field`'s, in the side chat `chat` or, with None, in the session.
    pub(super) fn owns(&self, chat: Option<EntityId>, field: Field) -> bool {
        self.owned_by(chat) && self.field == field
    }

    /// Whether `field` dictates now, in the side chat `chat` or, with None, in the session.
    pub(super) fn listening_in(&self, chat: Option<EntityId>, field: Field) -> bool {
        self.busy() && self.owns(chat, field)
    }

    /// Whether the side chat `chat`'s microphone menu is open.
    pub(super) fn side_menu_open(&self, chat: EntityId) -> bool {
        self.side_menu.as_ref().is_some_and(|menu| menu.entity_id() == chat)
    }

    /// Whether this dictation shows the privacy note: it has not yet been shown with a dictation that started, in this
    /// run or on this device (`told_on_device`, read once).
    fn privacy_note_due(&mut self, told_on_device: impl FnOnce() -> bool) -> bool {
        !*self.told_privacy.get_or_insert_with(told_on_device)
    }

    /// The dictation started listening with the note up: the person has been told. True only the first time, when the
    /// device should remember it. A dictation that fails before it listens (no microphone, denied, no service) does
    /// not count, so the next one that streams voice still shows the note (as Nexus UI marks it only on `listening`).
    fn privacy_note_heard(&mut self) -> bool {
        if self.told_privacy == Some(false) {
            self.told_privacy = Some(true);
            true
        } else {
            false
        }
    }
}

impl Workspace {
    /// The session composer's mic: stop its dictation, or start one there (a side chat's ends first).
    pub(super) fn toggle_dictation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dictation.listening_in(None, Field::Composer) {
            self.stop_dictation(cx);
        } else {
            self.start_dictation_into(None, window, cx);
        }
    }

    /// The mic of the editor in a sent message's place, in the session or the open Gateway chat: stop its dictation, or
    /// start one into `input` (another field's ends first).
    pub(super) fn toggle_edit_dictation(
        &mut self,
        input: Entity<TextareaState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dictation.listening_in(None, Field::Editor) {
            self.stop_dictation(cx);
        } else {
            self.start_dictating(Some(input), Field::Editor, window, cx);
        }
    }

    /// A message's editor opened: the composer goes quiet, so its dictation stops. Its words stay, and the last ones
    /// still land there.
    pub(super) fn quiet_composer_dictation(&mut self, cx: &mut Context<Self>) {
        if self.dictation.listening_in(None, Field::Composer) {
            self.stop_dictation(cx);
        }
    }

    /// The editor in the session or the Gateway chat sends or closes: its dictation ends now, keeping what is already
    /// in it.
    pub(super) fn cancel_edit_dictation(&mut self) {
        if self.dictation.owns(None, Field::Editor) {
            self.drop_dictation();
        }
    }

    /// The editor field open in the session or the open Gateway chat, if any.
    fn edit_input(&self) -> Option<&Entity<TextareaState>> {
        let session = match &self.view {
            super::View::Code(view) => view.editing.as_ref().map(|editing| &editing.input),
            _ => None,
        };
        session.or_else(|| {
            self.chat_edits
                .rewind
                .as_ref()
                .and_then(|open| open.editor.as_ref())
                .map(|(input, _)| input)
        })
    }

    /// The editor that dictates closed some other way (another session or chat opened, the side chat moved on).
    fn dictating_editor_gone(&self, cx: &App) -> bool {
        let Some(target) = self
            .dictation
            .target
            .as_ref()
            .filter(|_| self.dictation.field == Field::Editor)
        else {
            return false;
        };
        match &self.dictation.side {
            Some(chat) => !chat
                .upgrade()
                .is_some_and(|chat| chat.read(cx).edit_input() == Some(target)),
            None => self.edit_input() != Some(target),
        }
    }

    /// The text field dictation writes into: `target`, or the composer.
    fn dictation_field(&self) -> Entity<TextareaState> {
        self.dictation
            .target
            .clone()
            .unwrap_or_else(|| self.composer.text.clone())
    }

    /// Start dictating into `target`, or into the composer when it is None.
    pub(super) fn start_dictation_into(
        &mut self,
        target: Option<Entity<TextareaState>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_dictating(target, Field::Composer, window, cx);
    }

    /// Start dictating into `target` (the composer when None), which is `field`'s.
    pub(super) fn start_dictating(
        &mut self,
        target: Option<Entity<TextareaState>>,
        field: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(account) = self.account_gateway() else { return };
        if let Some(mut handle) = self.dictation.handle.take() {
            handle.cancel();
        }
        // A side chat that dictated folds its pill away; `start_side_dictation` names the side chat again.
        self.notify_dictating_side(cx);
        self.dictation.side = None;
        self.dictation.target = target;
        self.dictation.field = field;
        let (value, cursor) = {
            let state = self.dictation_field().read(cx);
            (state.value().to_string(), state.cursor())
        };
        let cursor = cursor.min(value.len());
        self.overlay.close_mic_menu();
        let state = &mut self.dictation;
        state.link = None;
        state.id += 1;
        state.mic = Mic::Starting;
        state.before = value[..cursor].to_string();
        state.after = value[cursor..].to_string();
        state.last = value.clone();
        state.levels = VecDeque::from(vec![0.; BARS]);
        state.started = None;
        // Remembered on this device only once the dictation listens (`on_dictation`).
        self.mic_note = state
            .privacy_note_due(crate::paths::dictation_notice_told)
            .then(|| PRIVACY.into());
        state.handle = account.dictate(state.id);
        if state.handle.is_none() {
            state.mic = Mic::Idle;
            return;
        }
        // The timer moves once a second; the window draws again for it.
        state._tick = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let Ok(busy) = this.update(cx, |this, cx| {
                    cx.notify();
                    this.notify_dictating_side(cx);
                    this.dictation.busy()
                }) else {
                    break;
                };
                if !busy {
                    break;
                }
            }
        }));
        match &self.dictation.target {
            Some(field) => field.update(cx, |field, cx| field.focus(window, cx)),
            None => self.focus_composer(window, cx),
        }
        cx.notify();
    }

    /// Stop listening and keep the last words. The button is back at once: the service's last words (up to a few
    /// seconds) land in the composer after it, unless the person typed in the meantime.
    pub(super) fn stop_dictation(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = &mut self.dictation.handle {
            handle.stop();
        }
        if self.dictation.busy() {
            self.dictation.mic = Mic::Idle;
            self.mic_note = None;
        }
        self.notify_dictating_side(cx);
        cx.notify();
    }

    /// End the session composer's dictation now, keeping what is already in the composer (on send, or a new chat). A
    /// side chat's dictation goes on: it ends with its own send (`end_side_dictation`).
    pub(super) fn cancel_dictation(&mut self) {
        if self.dictation.owned_by(None) {
            self.drop_dictation();
        }
    }

    /// End the session's dictation now, wherever it writes: the words already in place stay, late ones are dropped.
    fn drop_dictation(&mut self) {
        if let Some(mut handle) = self.dictation.handle.take() {
            handle.cancel();
        }
        if self.dictation.busy() {
            self.dictation.mic = Mic::Idle;
        }
        self.dictation.target = None;
        self.mic_note = None;
    }

    pub(super) fn on_dictation(&mut self, id: u64, event: DictationEvent, window: &mut Window, cx: &mut Context<Self>) {
        if id != self.dictation.id || self.dictation.handle.is_none() {
            return;
        }
        // An editor that closed without its Send or Cancel takes its dictation with it, so no words go out of sight.
        if self.dictating_editor_gone(cx) {
            match self.dictation.side.as_ref().map(|side| side.entity_id()) {
                Some(chat) => self.end_side_dictation(chat, cx),
                None => self.cancel_edit_dictation(),
            }
            cx.notify();
            return;
        }
        match event {
            // A stop while starting wins over the service's late hello.
            DictationEvent::Listening if self.dictation.mic == Mic::Starting => {
                self.dictation.mic = Mic::Listening;
                self.dictation.started = Some(Instant::now());
                // Voice streams from now, with the note up: it has been shown, so this device remembers it.
                if self.mic_note.as_ref().is_some_and(|note| note.as_ref() == PRIVACY)
                    && self.dictation.privacy_note_heard()
                {
                    crate::paths::mark_dictation_notice_told();
                }
            }
            DictationEvent::Listening => {}
            // The privacy note, when it is up, is the one that must be read; the fallback waits for the next time.
            DictationEvent::FellBack { wanted, using }
                if !self.mic_note.as_ref().is_some_and(|note| note.as_ref() == PRIVACY) =>
            {
                self.mic_note = Some(fell_back_note(&wanted, using.as_deref()).into());
                self.dictation.link = Some(NoteLink::Choose);
            }
            DictationEvent::FellBack { .. } => {}
            DictationEvent::Level(level) => {
                let levels = &mut self.dictation.levels;
                levels.pop_front();
                levels.push_back(level);
            }
            DictationEvent::Text(words) => {
                // Stopped, and the person has typed since: the late words would overwrite them.
                let field = self.dictation_field();
                if !self.dictation.busy() && *field.read(cx).value() != *self.dictation.last {
                    return;
                }
                let text = compose(&self.dictation.before, &words, &self.dictation.after);
                // The caret sits after the words, before what followed it.
                let head = &text[..text.len() - self.dictation.after.len()];
                let line = head.matches('\n').count() as u32;
                let character = head.rsplit('\n').next().unwrap_or("").chars().count() as u32;
                field.update(cx, |state, cx| {
                    state.set_value(super::slash::mention::pills::content(&text), window, cx);
                    state.set_cursor_position(Position { line, character }, window, cx);
                });
                if self.dictation.target.is_none() {
                    self.composer
                        .edit(cx, |composer, _| composer.empty = text.trim().is_empty());
                }
                self.suggestion = None;
                self.dictation.last = text;
            }
            DictationEvent::Finishing => {}
            DictationEvent::Ended => {
                self.dictation.mic = Mic::Idle;
                self.dictation.handle = None;
                self.mic_note = None;
            }
            // After a stop, a failure only loses the last words: no need to say so.
            DictationEvent::Failed(_) if !self.dictation.busy() => self.dictation.handle = None,
            DictationEvent::Failed(problem) => {
                self.dictation.mic = Mic::Refused;
                self.dictation.handle = None;
                self.mic_note = Some(problem.message().into());
                self.dictation.link = problem_link(problem);
            }
        }
        self.notify_dictating_side(cx);
        cx.notify();
    }

    /// Open `field`'s microphone menu and read the system's microphones for it, off the UI thread.
    pub(super) fn open_mic_menu(&mut self, field: Field, cx: &mut Context<Self>) {
        if self.dictation.busy() {
            return;
        }
        self.close_side_mic_menu(cx);
        self.overlay.close_attach_menu();
        self.open_overlay(Overlay::MicMenu);
        self.dictation.menu_field = field;
        self.list_microphones(cx);
        cx.notify();
    }

    /// Read the system's microphones for an open menu, off the UI thread.
    pub(super) fn list_microphones(&mut self, cx: &mut Context<Self>) {
        self.dictation.microphones = None;
        let listing = cx.background_executor().spawn(async { crate::microphones::list() });
        self.dictation._listing = Some(cx.spawn(async move |this, cx| {
            let microphones = listing.await;
            let _ = this.update(cx, |this, cx| {
                this.dictation.microphones = Some(microphones);
                if let Some(chat) = this.dictation.side_menu.as_ref().and_then(WeakEntity::upgrade) {
                    chat.update(cx, |_, cx| cx.notify());
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn close_mic_menu(&mut self) {
        self.overlay.close_mic_menu();
        self.dictation._listing = None;
    }

    /// Use `choice` from now on (None: the system default), and save it on this computer.
    pub(super) fn choose_microphone(&mut self, choice: Option<Choice>, cx: &mut Context<Self>) {
        self.close_mic_menu();
        self.close_side_mic_menu(cx);
        if let Err(problem) = crate::paths::save_dictation_microphone(choice.as_ref()) {
            self.composer
                .edit(cx, |composer, _| composer.note = Some(problem.into()));
        }
        self.dictation.choice = choice;
        // A note that asked for a microphone has its answer.
        if self.dictation.link == Some(NoteLink::Choose) {
            self.mic_note = None;
            self.dictation.link = None;
            if self.dictation.mic == Mic::Refused {
                self.dictation.mic = Mic::Idle;
            }
        }
        self.notify_dictating_side(cx);
        cx.notify();
    }

    pub(super) fn open_sound_settings(&mut self, cx: &mut Context<Self>) {
        self.close_mic_menu();
        self.close_side_mic_menu(cx);
        if !crate::microphones::open_sound_settings() {
            self.composer.edit(cx, |composer, _| {
                composer.note = Some("Nexus couldn't open the sound settings.".into())
            });
        }
        cx.notify();
    }

    /// Follow the dictation note's link. Choose opens the microphone menu of the field that shows the note.
    pub(super) fn follow_note_link(&mut self, link: NoteLink, cx: &mut Context<Self>) {
        let field = self.dictation.field;
        match link {
            NoteLink::Choose => match self.dictation.side.clone() {
                Some(chat) => self.open_side_mic_menu(chat, field, cx),
                None => self.open_mic_menu(field, cx),
            },
            NoteLink::Privacy => {
                if !crate::microphones::open_privacy_settings() {
                    self.composer.edit(cx, |composer, _| {
                        composer.note = Some("Nexus couldn't open the system settings.".into())
                    });
                }
                cx.notify();
            }
        }
    }

    /// The link at the end of dictation's note under the composer, while that note shows.
    pub(super) fn render_mic_note_link(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.composer_mic_note()?;
        self.mic_note_link("mic-note-link", palette, cx)
    }

    /// The link that follows dictation's note, when the note has one.
    fn mic_note_link(&self, id: &'static str, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let link = self.dictation.link?;
        Some(
            div()
                .id(id)
                .text_color(palette.foreground)
                .underline()
                .cursor_pointer()
                .child(link.label())
                .on_click(cx.listener(move |this, _, _, cx| this.follow_note_link(link, cx)))
                .into_any_element(),
        )
    }

    /// The session composer's mic (`mic_view.rs`). A side chat's dictation shows in the side chat, and the editor's in
    /// the editor, not here.
    pub(super) fn render_mic(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        if let Some(reason) = self.account_control_reason() {
            return super::mic_view::disabled_mic(reason, palette);
        }
        let look = self.dictation.look(None, Field::Composer, self.overlay.mic_menu());
        let actions = super::mic_actions::composer_actions(cx.weak_entity());
        super::mic_view::render_mic(&look, &actions, palette, cx)
    }

    /// Dictation in the editor in a sent message's place, in the session or the open Gateway chat: its mic, writing
    /// into `input`, and dictation's note while the editor dictates.
    pub(super) fn render_edit_dictation(
        &self,
        input: &Entity<TextareaState>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> super::message_editor::Dictation {
        let mic = match self.account_control_reason() {
            Some(reason) => super::mic_view::disabled_mic(reason, palette),
            None => {
                let look = self.dictation.look(None, Field::Editor, self.overlay.mic_menu());
                let actions = super::mic_actions::edit_actions(cx.weak_entity(), input.clone());
                super::mic_view::render_mic(&look, &actions, palette, cx)
            }
        };
        let note = self
            .mic_note
            .clone()
            .filter(|_| self.dictation.owns(None, Field::Editor))
            .map(|note| {
                let link = self.mic_note_link("edit-mic-note-link", palette, cx);
                super::message_editor::note_line(note, link, palette)
            });
        super::message_editor::Dictation { mic, note }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` brings GPUI's own `test` attribute, which expands to `#[test]` again.
    use core::prelude::v1::test;

    #[test]
    fn a_dictation_that_fails_before_listening_still_owes_the_privacy_note() {
        let mut state = MicState::new();
        let mut reads = 0;
        // First press on a device that never showed it: the note shows.
        assert!(state.privacy_note_due(|| {
            reads += 1;
            false
        }));
        // The service says no (Denied, NoMicrophone, Unavailable): nothing marks it, so the next press shows it again.
        assert!(state.privacy_note_due(|| unreachable!("the device is read once")));
        assert_eq!(reads, 1);
        // That one listens: told now, and the device remembers it once.
        assert!(state.privacy_note_heard());
        assert!(!state.privacy_note_heard());
        assert!(!state.privacy_note_due(|| unreachable!()));
    }

    /// One dictation in the window: only the composer it belongs to shows the pill or the refusal.
    #[test]
    fn only_the_dictating_composer_shows_it() {
        let mut state = MicState::new();
        assert!(state.owned_by(None));
        let side = Some(EntityId::from(7u64));
        state.mic = Mic::Listening;
        assert!(state.look(None, Field::Composer, false).listening);
        assert!(!state.look(side, Field::Composer, false).listening);
        state.mic = Mic::Refused;
        assert!(state.look(None, Field::Composer, false).refused);
        assert!(!state.look(side, Field::Composer, true).refused);
        assert!(state.look(side, Field::Composer, true).menu_open);
    }

    /// The editor in a message's place and the composer under it each show only their own dictation and menu.
    #[test]
    fn the_editor_and_its_composer_show_only_their_own_dictation() {
        let mut state = MicState::new();
        state.mic = Mic::Listening;
        state.field = Field::Editor;
        assert!(state.listening_in(None, Field::Editor));
        assert!(!state.listening_in(None, Field::Composer));
        assert!(state.look(None, Field::Editor, false).listening);
        assert!(!state.look(None, Field::Composer, false).listening);
        // One menu at a time: the open one is the field's that opened it.
        state.menu_field = Field::Editor;
        assert!(state.look(None, Field::Editor, true).menu_open);
        assert!(!state.look(None, Field::Composer, true).menu_open);
        // A refusal shows on the editor's mic only.
        state.mic = Mic::Refused;
        assert!(state.look(None, Field::Editor, false).refused);
        assert!(!state.look(None, Field::Composer, false).refused);
        // The pill's motion is each field's own, so both can be drawn at once.
        assert_ne!(
            state.look(None, Field::Editor, false).field,
            state.look(None, Field::Composer, false).field
        );
    }

    /// A side chat's editor dictating is not the session's editor, nor the side chat's composer.
    #[test]
    fn a_side_chats_editor_owns_only_its_own_dictation() {
        let mut state = MicState::new();
        state.mic = Mic::Starting;
        state.field = Field::Editor;
        state.side = Some(WeakEntity::new_invalid());
        let chat = state.side.as_ref().map(|side| side.entity_id());
        assert!(state.listening_in(chat, Field::Editor));
        assert!(!state.listening_in(chat, Field::Composer));
        assert!(!state.listening_in(None, Field::Editor));
        assert!(!state.look(None, Field::Editor, false).listening);
    }

    /// A missing or refused microphone says how to fix it, and the note ends with the fix.
    #[test]
    fn a_missing_or_refused_microphone_says_how_to_fix_it() {
        use crate::dictation::Problem;
        assert_eq!(
            Problem::NoMicrophone.message(),
            "No microphone found. Connect one, then try again."
        );
        assert_eq!(problem_link(Problem::NoMicrophone), Some(NoteLink::Choose));
        assert_eq!(problem_link(Problem::Denied), Some(NoteLink::Privacy));
        assert_eq!(problem_link(Problem::Failed), None);
        assert_eq!(
            fell_back_note("USB Mic", None),
            "USB Mic isn't connected. Using the system default."
        );
    }

    #[test]
    fn a_device_that_was_told_shows_no_note_and_writes_nothing() {
        let mut state = MicState::new();
        assert!(!state.privacy_note_due(|| true));
        assert!(!state.privacy_note_heard());
    }
}
