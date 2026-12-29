//! Voice mode in Code: a call that lives in every Code composer that can send a message, relaying to the session's
//! agent. The composer's parts come from `voice::in_composer`: Voice ⇄ End call, the mic ⇄ mute, the state word over
//! the box, the hint under it and the notice above it. ⇧⌘V starts and ends a call ([`toggle`]). Each turn the person speaks goes out through the composer, exactly as typed and sent with
//! Enter: into the session, which a send resumes or wakes, or, in New session, as the new session's first prompt with
//! the agent, model, project and machine the composer has chosen. Nexus says the agent's prose as it streams, sentence
//! by sentence within the brief's budget (`voice/relay.rs`, `voice/stream.rs`), and thinks while the agent works.
//! Approvals and questions stay cards in the session for the person to click. With Settings' "Answer cards by voice"
//! on (off by default), the call reads a card back and may answer it by voice (`session_voice_cards.rs`).
//!
//! Words said while the agent works are a steer, never dropped (`voice/call.rs`): they go out the same way, as a typed
//! follow-up that Enter queues behind the turn under way, and the call follows their answer.
//!
//! The call belongs to one place: New session or one session. A call opened in New session moves into the session its
//! first spoken turn starts, and follows that session's id once it is made. A session's call goes on while the person
//! looks at other views (`session_voice_away.rs`); a call in New session ends with its view, so the microphone never
//! stays open where nothing can take its words. When the call ends, its end-of-call card goes in the session's log as
//! a typed event (`wb_voice_call`), so the transcript draws it at its place and again when the session opens later
//! (`Block::Voice`).
//!
//! The main chat's composer (`View::Chat`) holds a call the same way: each spoken turn goes out through the chat's
//! send, as typed, and its answer is said as it streams (`voice/chat_relay.rs`). The call ends when another chat opens.
//! A chat has no typed events to keep a card in, so a chat's call leaves none. The side chat runs its own call
//! (`side_chat/voice.rs`).

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{View, Workspace};
use crate::code::Block;
use crate::palette::Palette;
use crate::voice::call::VoiceReply;
use crate::voice::chat_relay::{ChatRelay, Line};
use crate::voice::in_composer;
use crate::voice::relay::{CHAT, Relay, SESSION, session_message};
use crate::voice::{VoiceCall, VoiceEvent};

#[path = "session_voice_away.rs"]
pub(super) mod away;
#[path = "session_voice_cards.rs"]
mod cards;

/// What the call says when its message did not reach the session.
const UNSENT: &str = "The message didn't reach the session. Say it again.";

/// Where a call is open: New session, before its session exists, one session, or the main chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Place {
    New,
    Session(String),
    Chat,
}

/// The place the view shows, if it has a composer that takes a call.
pub(super) fn place_of(view: &View) -> Option<Place> {
    match view {
        View::NewCode => Some(Place::New),
        View::Code(view) => Some(Place::Session(view.id.clone())),
        View::Chat => Some(Place::Chat),
        _ => None,
    }
}

/// The open session's voice call, if any, and calls that ended until their card has landed.
#[derive(Default)]
pub(super) struct SessionVoice {
    call: Option<SessionCall>,
    ending: Vec<SessionCall>,
    /// Who confirms a risky approval said by voice: None asks Touch ID (`session_voice_cards.rs`).
    confirm: Option<std::sync::Arc<dyn nexus_desktop_core::vault_local::Authenticator>>,
}

struct SessionCall {
    place: Place,
    pane: Entity<VoiceCall>,
    /// The spoken turn waiting for the agent's turn to end.
    relay: Option<Relay>,
    /// In the main chat: the spoken turn waiting for its answer to end.
    chat: Option<ChatRelay>,
    /// In New session: the spoken turn that starts the session, until the session's view opens.
    launching: Option<u64>,
    /// The call's session is not on screen (`session_voice_away.rs`).
    away: Option<away::Away>,
    /// The card the followed turn waits on now: a spoken answer goes only to it (`session_voice_cards.rs`).
    card: Option<crate::voice::cards::Card>,
    _subscription: Subscription,
}

/// A call set aside while a session starts from New session ([`SessionVoice::set_aside`]).
#[must_use]
pub(super) struct Aside(Option<SessionCall>);

/// Whether the call at `call` moves into a session starting from New session: only while its spoken turn is the one
/// starting it (`launching`).
pub(super) fn moves_on_start(call: &Place, launching: Option<u64>) -> bool {
    *call == Place::New && launching.is_some()
}

/// What a spoken turn's send through the composer came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Sent {
    /// The turn went to the session, or waits for a hold there to lift: the relay watches the transcript after event
    /// `since`.
    Follow(i64),
    /// New session: the session is not made yet (a check or a hold first). The call moves when its view opens.
    Starting,
    /// The call already moved into the session the turn started.
    Moved,
    /// The composer refused it, and its note says why: the call says so.
    Refused(String),
}

/// What a spoken turn sent from `place` came to. `moved`: the call moved into a new session during the send. `left`:
/// the words are still in the composer. `note`: the composer's note after the send.
pub(super) fn sent(place: &Place, since: i64, moved: bool, left: bool, note: Option<&str>) -> Sent {
    if moved {
        return Sent::Moved;
    }
    if left && let Some(note) = note.filter(|note| !note.trim().is_empty()) {
        return Sent::Refused(note.to_string());
    }
    match place {
        Place::New => Sent::Starting,
        Place::Session(_) | Place::Chat => Sent::Follow(since),
    }
}

impl SessionVoice {
    /// The call, while one is open in `place`.
    pub(super) fn pane(&self, place: &Place, cx: &App) -> Option<Entity<VoiceCall>> {
        self.call
            .as_ref()
            .filter(|call| call.place == *place && !call.pane.read(cx).ended())
            .map(|call| call.pane.clone())
    }

    /// The view changed to `open`; `left` is the session whose view was just left, with its last event. A session's
    /// call goes on away from it; a call in New session or the chat ends with its view. Its pane closes; its card
    /// still lands.
    pub(super) fn view_changed(&mut self, open: Option<&Place>, left: Option<(&str, i64)>, cx: &mut App) {
        let Some(call) = self.call.as_mut() else { return };
        if Some(&call.place) == open {
            call.away = None;
            return;
        }
        match &call.place {
            Place::Session(id) => {
                let seen = left.filter(|(left, _)| left == id).map(|(_, seq)| seq);
                match (&mut call.away, seen) {
                    (Some(away), Some(seen)) => away.seen = away.seen.max(seen),
                    (Some(_), None) => {}
                    (None, seen) => call.away = Some(away::Away::new(seen.unwrap_or(i64::MIN))),
                }
            }
            Place::New | Place::Chat => self.end_call(cx),
        }
    }

    /// A session starts from New session, and its view opens through the chat (`reset_chat`): a call whose spoken turn
    /// starts it is set aside meanwhile, so the passing view does not end it. [`SessionVoice::bring_back`] it after.
    pub(super) fn set_aside(&mut self) -> Aside {
        let moves = self
            .call
            .as_ref()
            .is_some_and(|call| moves_on_start(&call.place, call.launching));
        Aside(if moves { self.call.take() } else { None })
    }

    /// The session started as `draft` shows: the call set aside goes on in it, and its spoken turn, the session's
    /// first message, is followed there.
    pub(super) fn bring_back(&mut self, aside: Aside, draft: &str, cx: &mut App) {
        let Aside(Some(mut call)) = aside else { return };
        if let Some(earlier) = self.call.take() {
            self.settle(earlier, cx);
        }
        call.place = Place::Session(draft.to_string());
        // Any message of the person's in the new session is the spoken turn.
        call.relay = call.launching.take().map(|turn| Relay::new(turn, i64::MIN));
        self.call = Some(call);
    }

    /// The session started as `draft` was made as `id`: a call in it follows the new id.
    pub(super) fn renamed(&mut self, draft: &str, id: &str) {
        if let Some(call) = self.call.as_mut()
            && call.place == Place::Session(draft.to_string())
        {
            call.place = Place::Session(id.to_string());
        }
    }

    /// End `call` and keep it until its card lands ([`VoiceEvent::Ended`]). A turn still waiting for the agent is not
    /// waited for: its session no longer shows, so its end would never be read here.
    fn settle(&mut self, mut call: SessionCall, cx: &mut App) {
        call.pane.update(cx, |pane, cx| pane.end(cx));
        let waiting = call.relay.take().map(|relay| relay.turn);
        if let Some(turn) = waiting.or(call.chat.take().map(|chat| chat.turn)) {
            answer(&call.pane, turn, VoiceReply::unanswered(), cx);
        }
        self.ending.push(call);
    }

    /// The call of `pane` landed its card: it goes. True when it was the open session's call.
    fn landed(&mut self, pane: &Entity<VoiceCall>) -> bool {
        self.ending.retain(|call| &call.pane != pane);
        let open = self.call.as_ref().is_some_and(|call| &call.pane == pane);
        if open {
            self.call = None;
        }
        open
    }

    /// `session`'s transcript moved, or the text its agent is still writing (`streaming`): the spoken turn hears its
    /// answer so far.
    pub(super) fn follow(&mut self, session: &str, blocks: &[Block], streaming: Option<&str>, cx: &mut App) {
        let Some(call) = self.call.as_mut().filter(|call| call.place.is(session)) else {
            return;
        };
        // The agent's step, for "status" and spoken progress notes (`voice/notes.rs`).
        call.pane.update(cx, |pane, cx| pane.session_moved(blocks, cx));
        let Some(relay) = call.relay.as_mut() else { return };
        let turn = relay.turn;
        let Some(answer) = relay.follow(blocks, streaming) else {
            return;
        };
        if answer.end.is_some() {
            call.relay = None;
        }
        call.card = answer.card.clone();
        call.pane.update(cx, |pane, cx| pane.relayed(turn, answer, cx));
    }

    /// Whether a spoken turn in the main chat waits for its answer.
    fn follows_chat(&self) -> bool {
        self.call.as_ref().is_some_and(|call| call.chat.is_some())
    }

    /// Another chat opens in the chat view, or the chat closes: a call in the chat ends with it.
    pub(super) fn end_chat(&mut self, cx: &mut App) {
        if self.call.as_ref().is_some_and(|call| call.place == Place::Chat)
            && let Some(call) = self.call.take()
        {
            self.settle(call, cx);
        }
    }

    /// The open chat's messages moved: a spoken turn hears its answer so far.
    pub(super) fn follow_chat(&mut self, lines: &[Line], cx: &mut App) {
        let Some(call) = self.call.as_mut().filter(|call| call.place == Place::Chat) else {
            return;
        };
        let Some(chat) = call.chat.as_ref() else { return };
        let turn = chat.turn;
        let Some(answer) = chat.follow(lines, false) else {
            return;
        };
        if answer.end.is_some() {
            call.chat = None;
        }
        call.pane.update(cx, |pane, cx| pane.relayed(turn, answer, cx));
    }

    /// A message to `session` failed to send, or the session started as it failed to start: a spoken turn waiting on
    /// it hears so, and the person can say it again.
    pub(super) fn unsent(&mut self, session: &str, cx: &mut App) {
        let Some(call) = self.call.as_mut().filter(|call| call.place.is(session)) else {
            return;
        };
        if let Some(relay) = call.relay.take() {
            answer(&call.pane, relay.turn, unsent_reply(), cx);
        }
    }
}

impl Place {
    fn is(&self, session: &str) -> bool {
        matches!(self, Place::Session(id) if id == session)
    }
}

fn unsent_reply() -> VoiceReply {
    VoiceReply::Problem {
        text: UNSENT.into(),
        offline: false,
    }
}

fn answer(pane: &Entity<VoiceCall>, turn: u64, reply: VoiceReply, cx: &mut App) {
    pane.update(cx, |pane, cx| pane.answered(turn, reply, cx));
}

/// The composer on screen, as far as voice cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Composer {
    /// New session's.
    New,
    /// A session's. `starting`: the session is still being made. `runs`: this window has commands for it.
    Session { starting: bool, runs: bool },
    /// The main chat's.
    Chat,
    /// The panel's chat: its own call holds its button (`chat_voice.rs`).
    Panel,
    /// No composer that takes a call.
    None,
}

/// Whether a Code composer shows the voice button: on a build with voice (macOS), signed in (a call spends the
/// account's AI usage), with this window running the Code sessions (not read-only while the Nexus app runs them), and
/// wherever that composer can send: New session, or a session at rest or at work, here or on a server, asleep or not.
/// A session still being made cannot take a message yet. It needs no agent API: the session's own agent answers.
/// The main chat's composer sends wherever it shows to someone signed in: its answers come from Gateway. The panel's
/// chat is a `View::Chat` too, but its own call offers its button there, so this one stays out.
pub(super) fn offered(built: bool, signed_in: bool, runner: bool, composer: Composer) -> bool {
    built
        && signed_in
        && match composer {
            Composer::New => runner,
            Composer::Session { starting, runs } => runner && !starting && runs,
            Composer::Chat => true,
            Composer::Panel | Composer::None => false,
        }
}

/// [`offered`] for the open view.
pub(super) fn available(ws: &Workspace) -> bool {
    let composer = match &ws.view {
        View::NewCode => Composer::New,
        View::Code(view) => Composer::Session {
            starting: view.pending.is_some(),
            runs: ws.runs(&view.id).is_some(),
        },
        View::Chat if ws.panel => Composer::Panel,
        View::Chat if matches!(ws.auth, super::Auth::SignedIn) => Composer::Chat,
        _ => Composer::None,
    };
    offered(
        crate::voice::speaker::BUILT,
        ws.session_account_gateway().is_some(),
        ws.runner.is_some(),
        composer,
    )
}

/// The call open in the view, if any.
fn open_pane(ws: &Workspace, cx: &App) -> Option<Entity<VoiceCall>> {
    place_of(&ws.view).and_then(|place| ws.code_state.voice.pane(&place, cx))
}

/// The call the workspace's composer holds: the panel's in the panel, this view's elsewhere. It stays until its card
/// has landed, so the controls fade out as it ends.
pub(super) fn composer_call(ws: &Workspace, cx: &App) -> Option<Entity<VoiceCall>> {
    if ws.panel {
        return super::chat_voice::pane(ws, cx);
    }
    open_pane(ws, cx)
}

/// The composer's call controls before the send circle, with the dictation `mic` in the place mute takes during a
/// call. Only the mic while trading or where no call is offered.
pub(super) fn composer_controls(
    ws: &Workspace,
    trading: bool,
    mic: AnyElement,
    palette: Palette,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let call = composer_call(ws, cx);
    let panel = super::chat_voice::available(ws);
    if call.is_none() && (trading || !(panel || available(ws))) {
        return mic;
    }
    let workspace = cx.weak_entity();
    let start = move |window: &mut Window, cx: &mut App| {
        workspace
            .update(cx, |ws, cx| match panel {
                true => super::chat_voice::start(ws, window, cx),
                false => start(ws, window, cx),
            })
            .ok();
    };
    let prefix = if panel { "panel-voice" } else { "code-voice" };
    in_composer::controls(prefix, call.as_ref(), Some(mic), start, palette, cx).into_any_element()
}

/// The call's state word over the composer's empty box.
pub(super) fn composer_overlay(ws: &Workspace, palette: Palette, cx: &App) -> Option<AnyElement> {
    let call = composer_call(ws, cx);
    let empty = ws.composer.text.read(cx).value().is_empty();
    in_composer::overlay(call.as_ref(), empty, 14.5, palette, cx)
}

/// The notice above the composer.
pub(super) fn composer_notice(ws: &Workspace, palette: Palette, cx: &mut Context<Workspace>) -> Option<AnyElement> {
    let call = composer_call(ws, cx);
    in_composer::notice("code-voice-notice", call.as_ref(), palette, cx)
}

/// The strip under the composer's box, with the call's hint laid over it while Nexus speaks.
pub(super) fn under_box(ws: &Workspace, strip: Option<AnyElement>, palette: Palette, cx: &App) -> Option<AnyElement> {
    let call = composer_call(ws, cx);
    in_composer::under_box("code-voice", call.as_ref(), strip, palette, cx)
}

/// A key during a call: Esc ends it; Space in the empty composer talks over Nexus. True when the call took it.
pub(super) fn key(ws: &Workspace, keystroke: &Keystroke, window: &Window, cx: &mut App) -> bool {
    let call = composer_call(ws, cx);
    let in_box = ws.composer.text.focus_handle(cx).is_focused(window);
    if keystroke.key == "space" && !in_box {
        return false;
    }
    // The side chat's box takes its own keys for its own call.
    if ws
        .open_side_chat()
        .is_some_and(|chat| chat.read(cx).composer_focused(window, cx))
    {
        return false;
    }
    let empty = ws.composer.text.read(cx).value().is_empty();
    in_composer::key(call.as_ref(), keystroke, empty, cx)
}

/// Enter during a call: the typed words go into it, and out through the composer as a spoken turn's do. True when the
/// call took them.
pub(super) fn send_into_call(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) -> bool {
    let call = composer_call(ws, cx);
    let text = ws.composer.text.read(cx).value().to_string();
    if !in_composer::type_words(call.as_ref(), &text, cx) {
        return false;
    }
    ws.composer.text.update(cx, |state, cx| state.set_value("", window, cx));
    true
}

/// ⇧⌘V: start a call in the composer in front, or end the one open. The side chat's, when its box has the focus; the
/// Assistant's on its page. True when a composer took it.
pub(super) fn toggle(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) -> bool {
    in_composer::mark_keyed();
    if let Some(chat) = ws
        .open_side_chat()
        .filter(|chat| chat.read(cx).composer_focused(window, cx))
    {
        chat.update(cx, |chat, cx| chat.toggle_voice(window, cx));
        return true;
    }
    if matches!(ws.view, View::Page(crate::pages::PageId::Agent))
        && let Some(page) = ws.assistant_kept_page()
    {
        page.update(cx, |page, cx| page.toggle_voice(window, cx));
        return true;
    }
    if let Some(call) = composer_call(ws, cx) {
        if ws.panel {
            super::chat_voice::end(ws, window, cx);
        } else {
            call.update(cx, |call, cx| call.end(cx));
        }
        return true;
    }
    if super::chat_voice::available(ws) {
        super::chat_voice::start(ws, window, cx);
        return true;
    }
    if available(ws) {
        start(ws, window, cx);
        return true;
    }
    false
}

/// Voice: start a call in the open session or New session. The microphone is asked for only now.
pub(super) fn start(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(gateway) = ws.session_account_gateway() else {
        return;
    };
    let speaker = gateway.voice();
    let senses: Rc<dyn crate::voice::Senses> = Rc::new(gateway);
    start_with(ws, senses, speaker, window, cx);
    // Settings › App's "Spoken progress notes" and "Answer cards by voice": a small settings file, read once as the call opens.
    let settings = crate::desktop_settings::load();
    let notes = settings.speaks_progress_notes();
    if let Some(pane) = open_pane(ws, cx) {
        pane.update(cx, |pane, _| pane.speak_progress_notes(notes));
    }
    let cards = settings.answers_cards_by_voice();
    if let Some(call) = ws.code_state.voice.call.as_ref() {
        call.pane.update(cx, |pane, _| pane.set_answers_cards(cards));
    }
}

/// [`start`] with its senses and voice given, for the tests.
pub(super) fn start_with(
    ws: &mut Workspace,
    senses: Rc<dyn crate::voice::Senses>,
    speaker: Box<dyn crate::voice::speaker::Speaker>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(place) = place_of(&ws.view) else { return };
    if ws.code_state.voice.pane(&place, cx).is_some() {
        return;
    }
    // A call of another session that still waits for its card is not dropped: its card lands where it belongs.
    if let Some(earlier) = ws.code_state.voice.call.take() {
        ws.code_state.voice.settle(earlier, cx);
    }
    let spoken_place = if place == Place::Chat { CHAT } else { SESSION };
    let pane = cx.new(|cx| VoiceCall::for_place(senses, speaker, spoken_place, cx));
    let subscription = cx.subscribe_in(&pane, window, |this: &mut Workspace, pane, event, window, cx| {
        on_event(this, pane, event, window, cx)
    });
    ws.code_state.voice.call = Some(SessionCall {
        place,
        pane,
        relay: None,
        chat: None,
        launching: None,
        away: None,
        card: None,
        _subscription: subscription,
    });
    ws.focus_composer(window, cx);
    cx.notify();
}

fn on_event(
    ws: &mut Workspace,
    pane: &Entity<VoiceCall>,
    event: &VoiceEvent,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    match event {
        VoiceEvent::Relay { turn, words } => relay(ws, pane, *turn, words, window, cx),
        // The card goes in the session's log; the transcript draws it once its read brings the event.
        VoiceEvent::Ended { summary, .. } => {
            let place = ws
                .code_state
                .voice
                .call
                .iter()
                .chain(&ws.code_state.voice.ending)
                .find(|call| &call.pane == pane)
                .map(|call| call.place.clone());
            if let (Some(summary), Some(Place::Session(session))) = (summary.clone(), place) {
                match ws.runs(&session) {
                    Some(runs) => runs.voice_call(session, summary.into()),
                    None => {
                        eprintln!("nexus-desktop-gpui: voice: session {session} no longer runs here; its card is lost")
                    }
                }
            }
            // A call that never reached a session has no log to hold its card.
            if ws.code_state.voice.landed(pane) {
                ws.focus_composer(window, cx);
            }
        }
        VoiceEvent::SwitchToText => ws.focus_composer(window, cx),
        VoiceEvent::Card {
            turn,
            request_id,
            answer,
        } => cards::answer(ws, pane, *turn, request_id, answer, window, cx),
        // A relayed call's turns land through the composer's send; the Assistant's events are not sent here.
        VoiceEvent::Kept(_) | VoiceEvent::Heard { .. } | VoiceEvent::Answered(_) => {}
    }
    cx.notify();
}

/// Send a spoken turn through the composer, as Enter sends what is typed (`submit_now`): into the session when it
/// rests, which wakes or resumes it, queued behind the turn under way when it works (a steer), and in New session as
/// the new session's first prompt. A draft typed in the composer goes to the stash first (`stash.rs`). Away from the
/// call's session, it goes to the session without the composer (`session_voice_away.rs`).
fn relay(
    ws: &mut Workspace,
    pane: &Entity<VoiceCall>,
    turn: u64,
    words: &str,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(call) = ws.code_state.voice.call.as_mut().filter(|call| &call.pane == pane) else {
        return;
    };
    let place = call.place.clone();
    let words = session_message(words);
    if words.is_empty() {
        return answer(pane, turn, unsent_reply(), cx);
    }
    if place_of(&ws.view).as_ref() != Some(&place) {
        return match &place {
            Place::Session(session) => away::relay(ws, pane, turn, session, words, cx),
            Place::New | Place::Chat => answer(pane, turn, unsent_reply(), cx),
        };
    }
    // A turn talked over is no longer followed: the place still answers it, unspoken.
    let earlier = call.relay.take().map(|relay| relay.turn);
    if let Some(earlier) = earlier.or(call.chat.take().map(|chat| chat.turn)) {
        answer(pane, earlier, VoiceReply::unanswered(), cx);
    }
    if place == Place::New {
        call.launching = Some(turn);
    }
    let since = match &ws.view {
        View::Code(view) => view.last_seq,
        // The chat's messages are counted: the spoken one is the first person's message after them.
        View::Chat => ws.open_chat.entries(cx).len() as i64,
        _ => i64::MIN,
    };
    // Typed words sent into the call show as typed; spoken ones carry "Spoken".
    if !pane.read(cx).typed() {
        in_composer::note_spoken(&words);
    }
    ws.stash_for_voice(window, cx);
    ws.composer
        .text
        .update(cx, |state, cx| state.set_value(words.clone(), window, cx));
    ws.composer.edit(cx, |composer, _| {
        composer.empty = false;
        composer.note = None;
    });
    ws.submit_now(false, window, cx);
    let left = ws.composer.text.read(cx).value().trim() == words;
    // A send held until its session is ready goes later, as one held for a limit: its note is no refusal
    // (`held_send.rs`).
    let note = ws
        .composer
        .state(cx)
        .note
        .clone()
        .filter(|_| !ws.code_state.held_send.is_held());
    let Some(call) = ws.code_state.voice.call.as_mut().filter(|call| &call.pane == pane) else {
        return;
    };
    match sent(&place, since, call.place != place, left, note.as_deref()) {
        Sent::Follow(since) if place == Place::Chat => call.chat = Some(ChatRelay::new(turn, since as usize)),
        Sent::Follow(since) => call.relay = Some(Relay::new(turn, since)),
        Sent::Starting | Sent::Moved => {}
        Sent::Refused(note) => {
            call.launching = None;
            answer(
                pane,
                turn,
                VoiceReply::Problem {
                    text: note,
                    offline: false,
                },
                cx,
            );
        }
    }
}

/// The open chat's messages moved (a delta, the answer's end, a stop): a spoken turn in the main chat or the panel's
/// hears its answer so far.
pub(super) fn follow_chat(ws: &mut Workspace, cx: &mut App) {
    if !ws.code_state.voice.follows_chat() && !ws.chat_turns.voice.follows() {
        return;
    }
    // The entries borrow `cx`, which the call needs back: what voice reads of them is copied out first.
    let owned: Vec<(bool, String, bool, bool, Option<String>)> = ws
        .open_chat
        .entries(cx)
        .iter()
        .map(|entry| {
            (
                entry.role == crate::model::Role::User,
                entry.streamed.to_string(),
                entry.streaming,
                entry.stopped,
                entry.error.as_deref().map(String::from),
            )
        })
        .collect();
    let lines: Vec<Line> = owned
        .iter()
        .map(|(user, text, streaming, stopped, error)| Line {
            user: *user,
            text,
            streaming: *streaming,
            stopped: *stopped,
            error: error.as_deref(),
        })
        .collect();
    ws.code_state.voice.follow_chat(&lines, cx);
    ws.chat_turns.voice.follow(&lines, cx);
}

#[cfg(test)]
#[path = "session_voice_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "session_voice_stream_tests.rs"]
mod stream_tests;

#[cfg(test)]
#[path = "session_voice_away_tests.rs"]
mod away_tests;
