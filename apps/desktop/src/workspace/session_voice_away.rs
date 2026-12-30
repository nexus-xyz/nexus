//! A session's voice call while the person looks at another view. The call stays up: the microphone stays open, each
//! spoken turn still goes to the call's session as a typed follow-up (`runs.send`, queued as Enter queues it), and the
//! call reads that session's transcript itself to follow the answer, since the open view reads only its own. A pill in
//! the top bar says a call is on, opens its session, and ends it.
//!
//! The call ends when the person ends it, when its session is archived or deleted, when the organization changes, and
//! on the pane's own end conditions. A call in New session or in the chat still ends with its view
//! (`session_voice.rs`).

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::{View, Workspace};
use super::{Place, SessionVoice, answer, unsent_reply};
use crate::code::CodeStore;
use crate::palette::Palette;
use crate::voice::VoiceCall;
use crate::voice::call::VoiceReply;
use crate::voice::composer_view as view;
use crate::voice::relay::Relay;
use nexus_desktop_ui::motion;

/// A call whose session is not on screen.
#[derive(Default)]
pub(super) struct Away {
    /// The last event of the session known here: a turn sent now is the first message after it.
    pub(super) seen: i64,
    /// The call's own read of its session's transcript, while one runs.
    reading: Option<Task<()>>,
    /// The session changed during the read: read once more after it.
    read_again: bool,
}

impl Away {
    pub(super) fn new(seen: i64) -> Away {
        Away {
            seen,
            ..Away::default()
        }
    }
}

/// Whether the session of a call has ended. `listed`: the session in the session list, with whether it is archived;
/// `listing`: the list holds any project (an empty list is still loading, not a list without the session); `draft`:
/// the session is still being made, so it is not listed yet.
pub(super) fn session_ended(listed: Option<bool>, listing: bool, draft: bool) -> bool {
    match listed {
        Some(archived) => archived,
        None => listing && !draft,
    }
}

/// Whether `id` names a session still being made (`CodeView::is_draft`).
fn is_draft(id: &str) -> bool {
    id.starts_with("draft-")
}

impl SessionVoice {
    /// The session the call is in, when the person looks elsewhere.
    pub(in crate::workspace) fn away_session(&self) -> Option<&str> {
        let call = self.call.as_ref()?;
        match (&call.place, &call.away) {
            (Place::Session(id), Some(_)) => Some(id),
            _ => None,
        }
    }

    /// End the call, wherever it is: the person ended it from the pill, the session ended, or the organization
    /// changed. Its card still lands.
    pub(in crate::workspace) fn end_call(&mut self, cx: &mut App) {
        if let Some(call) = self.call.take() {
            self.settle(call, cx);
        }
    }
}

/// A spoken turn while the call's session `session` is not on screen: it goes to the session as the composer's Enter
/// sends it, queued behind a turn under way, and the call follows the first message after the last event known.
pub(super) fn relay(
    ws: &mut Workspace,
    pane: &Entity<VoiceCall>,
    turn: u64,
    session: &str,
    words: String,
    cx: &mut Context<Workspace>,
) {
    let Some((runs, route)) = ws.routed(session) else {
        return answer(pane, turn, unsent_reply(), cx);
    };
    let Some(call) = ws.code_state.voice.call.as_mut().filter(|call| &call.pane == pane) else {
        return;
    };
    // A turn talked over or steered past is no longer followed: the session still answers it, unspoken.
    if let Some(earlier) = call.relay.take() {
        answer(pane, earlier.turn, VoiceReply::unanswered(), cx);
    }
    let since = call.away.as_ref().map_or(i64::MIN, |away| away.seen);
    call.relay = Some(Relay::new(turn, since));
    // As the composer's Enter: the message shows where it goes until the session logs it, and a cloud machine that
    // sleeps wakes for it (`outgoing.rs`).
    let id = route.thread().to_string();
    let running = ws
        .session_by_id(&id)
        .is_some_and(|session| session.status == crate::code::Status::Running);
    let place = ws.cloud_ui.sessions.outgoing().place_for(&id, running);
    let message_id = nexus_desktop_sessions::send_once::new_id();
    ws.sending(&id, message_id.clone(), words.clone(), None, place, cx);
    runs.send(&route, message_id, words, Default::default(), true);
    read(ws, cx);
}

/// The sessions moved: a call away from its session ends if the session ended, and reads its transcript when a spoken
/// turn waits for its answer.
pub(in crate::workspace) fn refresh(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    let Some(Place::Session(id)) = ws.code_state.voice.call.as_ref().map(|call| call.place.clone()) else {
        return;
    };
    let listed = ws.session_by_id(&id).map(|session| session.archived);
    if session_ended(listed, !ws.projects.is_empty(), is_draft(&id)) {
        ws.code_state.voice.end_call(cx);
        cx.notify();
        return;
    }
    read(ws, cx);
}

/// Read the call's session's transcript away from the UI thread, as the open view reads its own
/// (`read_code_transcript`), and feed it to the spoken turn waiting for its answer.
fn read(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    let Some(call) = ws.code_state.voice.call.as_mut() else {
        return;
    };
    let (Place::Session(id), Some(away)) = (&call.place, call.away.as_mut()) else {
        return;
    };
    if call.relay.is_none() {
        return;
    }
    if away.reading.is_some() {
        away.read_again = true;
        return;
    }
    let id = id.clone();
    let machines = ws.machine_source.clone();
    let machine = machines.machine_of(&id);
    let local = ws.code.as_ref().map(CodeStore::reader);
    let session = id.clone();
    let read = cx.background_executor().spawn(async move {
        match machine {
            Some(machine) => machines.transcript(&machine, &session, false),
            None => local.map(|reader| reader.transcript(&session, None, false)),
        }
    });
    away.reading = Some(cx.spawn(async move |this, cx| {
        let result = read.await;
        if let Err(error) = this.update(cx, |ws, cx| landed(ws, &id, result, cx)) {
            log::debug!("voice: a session's read landed after the window closed: {error}");
        }
    }));
}

fn landed(
    ws: &mut Workspace,
    id: &str,
    result: Option<Result<crate::code::Transcript, String>>,
    cx: &mut Context<Workspace>,
) {
    let Some(call) = ws.code_state.voice.call.as_mut().filter(|call| call.place.is(id)) else {
        return;
    };
    let Some(away) = call.away.as_mut() else { return };
    away.reading = None;
    let again = std::mem::take(&mut away.read_again);
    match result {
        Some(Ok(read)) => {
            away.seen = away.seen.max(read.last);
            let store = crate::stream::DraftStore::from_machine(ws.machine_source.machine_of(id));
            let streaming = crate::stream::text(&store, id);
            ws.code_state.voice.follow(id, &read.blocks, streaming.as_deref(), cx);
        }
        Some(Err(error)) => log::debug!("voice: the call's session could not be read: {error}"),
        None => {}
    }
    if again {
        read(ws, cx);
    }
}

/// The top bar's pill over a view other than the call's session: the call's dots, "Voice · {title}", Open goes back to
/// the session, End ends it. It fades in over 200 ms and out over 150 ms.
pub(in crate::workspace) fn pill(ws: &Workspace, palette: Palette, cx: &mut Context<Workspace>) -> Option<AnyElement> {
    let shown = away_call(ws, cx);
    let (phase, (id, title, dots)) = motion::presence_of_for("voice-away", shown, view::EXIT, cx)?;
    let button = |name: &'static str, label: &'static str| {
        div()
            .id(name)
            .debug_selector(move || name.to_string())
            .h(px(22.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded_full()
            .text_size(px(12.5))
            .text_color(palette.foreground)
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover))
            .child(label)
    };
    let pill = h_flex()
        .id("voice-away")
        .debug_selector(|| "voice-away".into())
        .flex_none()
        .max_w(px(320.))
        .h(px(28.))
        .gap(px(6.))
        .pl(px(10.))
        .pr(px(3.))
        .rounded_full()
        .border_1()
        .border_color(palette.border)
        .bg(palette.selected)
        .children(dots)
        .child(
            div()
                .min_w(px(0.))
                .text_size(px(12.5))
                .text_color(palette.muted)
                .whitespace_nowrap()
                .text_ellipsis()
                .overflow_hidden()
                .child(format!("Voice · {title}")),
        )
        .child(
            button("voice-away-open", "Open").on_click(cx.listener(move |this, _, window, cx| {
                this.open_code(&id, window, cx);
            })),
        )
        .child(button("voice-away-end", "End").on_click(cx.listener(|this, _, _, cx| {
            this.code_state.voice.end_call(cx);
            cx.notify();
        })));
    Some(view::fade_presence(
        "voice-away-fade".into(),
        phase,
        pill.into_any_element(),
    ))
}

/// The call away from its session, while another view shows: its session, title and dots.
fn away_call(ws: &Workspace, cx: &App) -> Option<(String, String, Option<Entity<crate::voice::dots::CallDots>>)> {
    let id = ws.code_state.voice.away_session()?.to_string();
    if matches!(&ws.view, View::Code(view) if view.id == id) {
        return None;
    }
    let call = ws.code_state.voice.call.as_ref()?;
    if call.pane.read(cx).ended() {
        return None;
    }
    let title = ws
        .session_by_id(&id)
        .map(|session| session.title.clone())
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| "a session".into());
    Some((id, title, Some(call.pane.read(cx).dots())))
}
