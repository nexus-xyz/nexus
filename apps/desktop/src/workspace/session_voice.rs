//! Voice mode in the open Code session (`crate::voice`): the Assistant's voice button and pane, relaying to the
//! session's agent. Each turn the person speaks goes to the session as their message, exactly as typed; when the
//! agent's turn ends, Nexus says a short version of its answer (`voice/relay.rs`). Approvals and questions stay cards
//! in the session for the person to click: voice never answers them.
//!
//! The call belongs to one session. Opening another view ends it, so the microphone never stays open behind it. When
//! the call ends, its end-of-call card goes in the session's log as a typed event (`wb_voice_call`), so the transcript
//! draws it at its place and again when the session opens later (`Block::Voice`).

use std::rc::Rc;

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{View, Workspace};
use crate::code::Block;
use crate::palette::Palette;
use crate::voice::call::VoiceReply;
use crate::voice::relay::{Relay, Relayed, session_message};
use crate::voice::{VoiceEvent, VoicePane};

/// What the call says when its message did not reach the session.
const UNSENT: &str = "The message didn't reach the session. Say it again.";

/// The open session's voice call, if any, and calls that ended until their card has landed.
#[derive(Default)]
pub(super) struct SessionVoice {
    call: Option<SessionCall>,
    ending: Vec<SessionCall>,
}

struct SessionCall {
    session: String,
    pane: Entity<VoicePane>,
    /// The spoken turn waiting for the agent's turn to end.
    relay: Option<Relay>,
    _subscription: Subscription,
}

impl SessionVoice {
    /// The pane, while a call is open in `session`.
    pub(super) fn pane(&self, session: &str, cx: &App) -> Option<Entity<VoicePane>> {
        self.call
            .as_ref()
            .filter(|call| call.session == session && !call.pane.read(cx).ended())
            .map(|call| call.pane.clone())
    }

    /// End the call unless it belongs to `open`, the session that shows now. Its pane closes; its card still lands.
    pub(super) fn end_unless(&mut self, open: Option<&str>, cx: &mut App) {
        if self
            .call
            .as_ref()
            .is_some_and(|call| Some(call.session.as_str()) != open)
            && let Some(call) = self.call.take()
        {
            self.settle(call, cx);
        }
    }

    /// End `call` and keep it until its card lands ([`VoiceEvent::Ended`]). A turn still waiting for the agent is not
    /// waited for: its session no longer shows, so its end would never be read here.
    fn settle(&mut self, mut call: SessionCall, cx: &mut App) {
        call.pane.update(cx, |pane, cx| pane.end(cx));
        if let Some(relay) = call.relay.take() {
            answer(&call.pane, relay.turn, VoiceReply::unanswered(), cx);
        }
        self.ending.push(call);
    }

    /// The call of `pane` landed its card: it goes. True when it was the open session's call.
    fn landed(&mut self, pane: &Entity<VoicePane>) -> bool {
        self.ending.retain(|call| &call.pane != pane);
        let open = self.call.as_ref().is_some_and(|call| &call.pane == pane);
        if open {
            self.call = None;
        }
        open
    }

    /// `session`'s transcript moved: say what it gives the spoken turn, the end of the agent's turn above all.
    pub(super) fn follow(&mut self, session: &str, blocks: &[Block], cx: &mut App) {
        let Some(call) = self.call.as_mut().filter(|call| call.session == session) else {
            return;
        };
        let Some(relay) = call.relay.as_mut() else { return };
        let turn = relay.turn;
        let reply = match relay.follow(blocks) {
            Some(Relayed::Finished(reply)) => {
                call.relay = None;
                reply
            }
            Some(Relayed::NeedsYou(reply)) => reply,
            None => return,
        };
        answer(&call.pane, turn, reply, cx);
    }

    /// A message to `session` failed to send: a spoken turn waiting on it hears so, and the person can say it again.
    pub(super) fn unsent(&mut self, session: &str, cx: &mut App) {
        let Some(call) = self.call.as_mut().filter(|call| call.session == session) else {
            return;
        };
        if let Some(relay) = call.relay.take() {
            answer(&call.pane, relay.turn, unsent_reply(), cx);
        }
    }
}

fn unsent_reply() -> VoiceReply {
    VoiceReply::Problem {
        text: UNSENT.into(),
        offline: false,
    }
}

fn answer(pane: &Entity<VoicePane>, turn: u64, reply: VoiceReply, cx: &mut App) {
    pane.update(cx, |pane, cx| pane.answered(turn, reply, cx));
}

/// Whether the open session's composer shows the voice button: on a build with voice (macOS), signed in (a call spends
/// the account's AI usage), and in a session that runs here or on a server, not one still starting. It needs no agent
/// API: the session's own agent answers.
pub(super) fn available(ws: &Workspace) -> bool {
    crate::voice::speaker::BUILT
        && ws.session_account_gateway().is_some()
        && matches!(&ws.view, View::Code(view) if view.pending.is_none() && ws.runs(&view.id).is_some())
}

/// The voice button before the send circle, dimmed while the call is open.
pub(super) fn button(ws: &Workspace, palette: Palette, cx: &mut Context<Workspace>) -> Stateful<Div> {
    let in_call = match &ws.view {
        View::Code(view) => ws.code_state.voice.pane(&view.id, cx).is_some(),
        _ => false,
    };
    crate::voice::pane::button("code-voice", in_call, palette).when(!in_call, |button| {
        button.on_click(cx.listener(|this, _, window, cx| start(this, window, cx)))
    })
}

/// The voice button: open the pane in the open session. The microphone is asked for only now.
pub(super) fn start(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(gateway) = ws.session_account_gateway() else {
        return;
    };
    let speaker = gateway.voice();
    let senses: Rc<dyn crate::voice::pane::Senses> = Rc::new(crate::voice::BackendSenses(gateway));
    start_with(ws, senses, speaker, window, cx);
}

/// [`start`] with its senses and voice given, for the tests.
pub(super) fn start_with(
    ws: &mut Workspace,
    senses: Rc<dyn crate::voice::pane::Senses>,
    speaker: Box<dyn crate::voice::speaker::Speaker>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let View::Code(view) = &ws.view else { return };
    let session = view.id.clone();
    if ws.code_state.voice.pane(&session, cx).is_some() {
        return;
    }
    // A call of another session that still waits for its card is not dropped: its card lands where it belongs.
    if let Some(earlier) = ws.code_state.voice.call.take() {
        ws.code_state.voice.settle(earlier, cx);
    }
    let pane = cx.new(|cx| VoicePane::for_session(senses, speaker, window, cx));
    let owner = session.clone();
    let subscription = cx.subscribe_in(&pane, window, move |this: &mut Workspace, pane, event, window, cx| {
        on_event(this, &owner, pane, event, window, cx)
    });
    ws.code_state.voice.call = Some(SessionCall {
        session,
        pane,
        relay: None,
        _subscription: subscription,
    });
    cx.notify();
}

fn on_event(
    ws: &mut Workspace,
    session: &str,
    pane: &Entity<VoicePane>,
    event: &VoiceEvent,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    match event {
        VoiceEvent::Relay { turn, words } => relay(ws, *turn, words, cx),
        // The card goes in the session's log; the transcript draws it once its read brings the event.
        VoiceEvent::Ended { summary, .. } => {
            if let Some(summary) = summary.clone() {
                match ws.runs(session) {
                    Some(runs) => runs.voice_call(session.to_string(), summary.into()),
                    None => {
                        eprintln!("nexus-desktop-gpui: voice: session {session} no longer runs here; its card is lost")
                    }
                }
            }
            if ws.code_state.voice.landed(pane) {
                ws.focus_composer(window, cx);
            }
        }
        VoiceEvent::SwitchToText => ws.focus_composer(window, cx),
        VoiceEvent::Kept(_) => {}
    }
    cx.notify();
}

/// Send a spoken turn to the session's agent, as the composer's Enter sends it: into the session when it rests, queued
/// behind the turn under way when it works.
fn relay(ws: &mut Workspace, turn: u64, words: &str, cx: &mut Context<Workspace>) {
    let Some(call) = ws.code_state.voice.call.as_ref() else {
        return;
    };
    let pane = call.pane.clone();
    let target = match &ws.view {
        View::Code(view) if view.id == call.session => ws.runs(&view.id).map(|runs| (runs, view.last_seq)),
        _ => None,
    };
    let Some((runs, since)) = target else {
        return answer(&pane, turn, unsent_reply(), cx);
    };
    let session = call.session.clone();
    let queued = ws.code_running();
    ws.sending_to_cloud(&session);
    runs.send(session, session_message(words), Default::default(), queued);
    if let Some(call) = ws.code_state.voice.call.as_mut() {
        call.relay = Some(Relay::new(turn, since));
    }
}

/// The session's view with the call's pane beside it, or over it in a narrow window, as the Assistant places it.
pub(super) fn beside(ws: &Workspace, session: AnyElement, window: &Window, palette: Palette, cx: &App) -> AnyElement {
    let pane = match &ws.view {
        View::Code(view) => ws.code_state.voice.pane(&view.id, cx),
        _ => None,
    };
    let Some(pane) = pane else { return session };
    let wide = f32::from(window.viewport_size().width) >= 900.;
    h_flex()
        .relative()
        .size_full()
        .child(div().flex_1().min_w(px(0.)).h_full().child(session))
        .child(
            div()
                .h_full()
                .flex_none()
                .map(|frame| {
                    if wide {
                        frame
                            .w(px(crate::voice::pane::WIDTH))
                            .border_l_1()
                            .border_color(palette.border)
                    } else {
                        frame.absolute().top_0().left_0().size_full()
                    }
                })
                .child(pane),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "session_voice_tests.rs"]
mod tests;
