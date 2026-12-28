//! Voice answers a card in a Code session, behind Settings' "Answer cards by voice", off by default. The call reads
//! the card back and turns the person's words into an answer (`voice/call.rs`, `voice/cards.rs`); this sends it.
//!
//! - The answer goes only to the card that waits now, in the turn the call follows now: its request id must match.
//!   A card answered on the screen, or replaced by a newer one, takes no spoken answer.
//! - It goes the way a click on the card goes, with the person's own session: the dock's tool request answer when
//!   the session is on screen (`permission_queue.rs`), else the session's `wb_approve` (`Runs::approve`), as the
//!   dock does for a question. No new permission: the person answers, through the app.
//! - A risky approval asks Touch ID first (`touch_id.rs`); without "approved", nothing is sent and the card waits.

use std::sync::Arc;

use gpui_kit::{AppContext as _, Context, Entity, Window};
use nexus_desktop_core::vault_local::{Auth, Authenticator};
use nexus_workbench::event::Decision;
use serde_json::{Map, Value};

use super::super::code_dock::{question_answers, questions_of};
use super::super::{View, Workspace};
use super::{Place, SessionVoice};
use crate::voice::VoicePane;
use crate::voice::cards::{Card, CardAnswer};

impl SessionVoice {
    /// Who confirms a risky approval: Touch ID, or a fake in the tests.
    fn confirmer(&self) -> Arc<dyn Authenticator> {
        self.confirm
            .clone()
            .unwrap_or_else(|| Arc::new(crate::touch_id::TouchId))
    }

    /// The card the call's turn `turn` waits on now, with its session, if its request id is `request_id`.
    fn bound(&self, pane: &Entity<VoicePane>, turn: u64, request_id: &str) -> Option<(String, Card)> {
        let call = self.call.as_ref().filter(|call| &call.pane == pane)?;
        let Place::Session(session) = &call.place else {
            return None;
        };
        if call.relay.as_ref().map(|relay| relay.turn) != Some(turn) {
            return None;
        }
        let card = call.card.as_ref().filter(|card| card.request_id == request_id)?;
        Some((session.clone(), card.clone()))
    }
}

/// The call answered card `request_id` in turn `turn`: send it, if that card still waits.
pub(super) fn answer(
    ws: &mut Workspace,
    pane: &Entity<VoicePane>,
    turn: u64,
    request_id: &str,
    answer: &CardAnswer,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some((session, card)) = ws.code_state.voice.bound(pane, turn, request_id) else {
        log::debug!("voice: a spoken answer for card {request_id} came after it stopped waiting; not sent");
        return;
    };
    match answer {
        CardAnswer::Allow { confirm: false } => send(ws, &session, &card, Decision::Allow, None, None, cx),
        CardAnswer::Deny => send(ws, &session, &card, Decision::Deny, None, None, cx),
        CardAnswer::Text(words) => {
            let (answers, receipt) = question_answer(&card.input, words);
            send(ws, &session, &card, Decision::Allow, Some(receipt), Some(answers), cx);
        }
        CardAnswer::Allow { confirm: true } => {
            let confirmer = ws.code_state.voice.confirmer();
            let reason = format!(
                "approve what the agent asks: {}",
                nexus_workbench::hidden_chars::show_hidden(card.summary.trim())
            );
            let pane = pane.clone();
            let request_id = request_id.to_string();
            cx.spawn_in(window, async move |this, cx| {
                let auth = cx.background_spawn(async move { confirmer.ask(&reason) }).await;
                let sent = this.update(cx, |ws, cx| {
                    if !matches!(auth, Auth::Approved) {
                        log::debug!("voice: Touch ID did not approve card {request_id}; it waits on the screen");
                        return;
                    }
                    // Still the card that waits: Touch ID may take a while.
                    if let Some((session, card)) = ws.code_state.voice.bound(&pane, turn, &request_id) {
                        send(ws, &session, &card, Decision::Allow, None, None, cx);
                    }
                });
                if let Err(error) = sent {
                    log::debug!("voice: Touch ID answered after the window closed: {error}");
                }
            })
            .detach();
        }
    }
}

/// Send the answer as a click on the card does: through the dock when its session is on screen and the card is a
/// tool request there, else through the session's `wb_approve`.
fn send(
    ws: &mut Workspace,
    session: &str,
    card: &Card,
    decision: Decision,
    message: Option<String>,
    answers: Option<Map<String, Value>>,
    cx: &mut Context<Workspace>,
) {
    let in_dock = matches!(&ws.view, View::Code(view) if view.id == session
    && view.blocks.iter().any(|block| {
        super::super::permission_queue::tool_request(block) == Some(card.request_id.as_str())
    }));
    if in_dock {
        ws.answer_tool_request_with_message(card.request_id.clone(), decision, None, message, cx);
        return;
    }
    let Some(runs) = ws.runs(session) else {
        log::debug!("voice: session {session} no longer runs here; the card waits on the screen");
        return;
    };
    runs.approve(
        session.to_string(),
        card.request_id.clone(),
        decision,
        message,
        None,
        answers,
    );
    cx.notify();
}

/// A one-question card's answer: an option the words name, else the words, and the receipt the log keeps.
fn question_answer(input: &Value, words: &str) -> (Map<String, Value>, String) {
    let questions = questions_of(input);
    let spoken = words.trim().trim_end_matches(['.', '!', '?']).trim();
    let value = questions
        .first()
        .and_then(|question| {
            question
                .options
                .iter()
                .find(|(label, _)| label.eq_ignore_ascii_case(spoken))
                .map(|(label, _)| label.clone())
        })
        .unwrap_or_else(|| words.trim().to_string());
    let answers = question_answers(&questions, &[vec![value.clone()]]);
    (answers, value)
}

#[cfg(test)]
#[path = "session_voice_cards_tests.rs"]
mod tests;
