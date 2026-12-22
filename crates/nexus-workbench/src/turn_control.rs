//! Gateway's Stop for one input, and its fence, in a session Gateway owns (`bot_turns`).
//!
//! - [`Workbench::interrupt_input`] (`wb_interrupt` with `messageId`) acts on that input's turn only: it stops the
//!   turn when it runs, takes the input out of the queue when it waits, and cancels it for good when the host never
//!   had it, so a later delivery of it is refused. A turn after it is untouched, and no halt is set.
//! - [`Workbench::fence_thread`] (`wb_thread_fence`) closes the session for good: no send reaches it, its resume
//!   included; its waiting inputs are cancelled, its running turn stops, and a cut turn gets its last end.
//!
//! Both answer only for a session Gateway owns, and only to Gateway's own stream (`gateway_owned`).

use crate::bot_turns::{self, NOT_OWNED_REFUSAL};
use crate::event::WbEvent;
use crate::store::{Receipt, ReceiptState};
use crate::{InterruptSource, Result, Workbench, now_ms};

/// A send to, or a resume of, a session Gateway fenced.
pub const FENCED_REFUSAL: &str = "fenced: Gateway closed this bot's conversation: it takes no more input.";

/// `wb_interrupt` with `messageId`: what became of that input.
pub const INTERRUPTED: &str = "interrupted";
pub const NOT_STARTED: &str = "not_started";
pub const ENDED: &str = "ended";

/// Why an input ended without its own end.
const STOPPED: &str = "interrupted";
const FENCED: &str = "fenced";

/// Where a waiting input is in the live run.
enum Place {
    /// Still in its queue: taken out now.
    TakenOut,
    /// Given to the agent: its turn runs, or begins.
    Running(String),
    /// Not in a live run: the log's queue holds it, or nothing does.
    Absent,
}

impl Workbench {
    /// Stops input `message_id` of Gateway-owned session `thread_id` (module doc): [`INTERRUPTED`] when its turn
    /// ran (or was cut and waits to resume), [`NOT_STARTED`] when it never began, which holds for good, and
    /// [`ENDED`] when its turn had already ended.
    pub fn interrupt_input(&self, thread_id: &str, message_id: &str) -> Result<&'static str> {
        self.admit_control(thread_id)?;
        if !self.gateway_owned(thread_id) {
            return Err(NOT_OWNED_REFUSAL.into());
        }
        // An id the host never logged is cancelled in the transaction that finds it unknown, so a send of it that
        // comes later is refused (`bot_turns::refuse_cancelled`).
        let receipt = self.append_atomic(|store| {
            let receipt = store.receipt(thread_id, message_id)?;
            if receipt.is_none() {
                store.receipt_cancelled(thread_id, message_id, STOPPED, now_ms())?;
            }
            Ok((receipt, Vec::new()))
        })?;
        let Some(receipt) = receipt else {
            return Ok(NOT_STARTED);
        };
        // A waiting input that the agent took meanwhile is stopped as a running one.
        let receipt = match receipt.state {
            ReceiptState::Queued => match self.take_out(thread_id, &receipt, STOPPED)? {
                Some(turn_id) => Receipt {
                    state: ReceiptState::Started,
                    turn_id: Some(turn_id),
                    ..receipt
                },
                None => self.store().receipt(thread_id, message_id)?.unwrap_or(receipt),
            },
            _ => receipt,
        };
        match receipt.state {
            ReceiptState::Cancelled | ReceiptState::Queued => Ok(NOT_STARTED),
            ReceiptState::Ended => Ok(ENDED),
            ReceiptState::Started if receipt.cut => {
                self.settle_cut(thread_id, STOPPED);
                Ok(INTERRUPTED)
            }
            ReceiptState::Started => {
                let turn = receipt.turn_id.as_deref().unwrap_or_default();
                if self.stop_turn_of(thread_id, InterruptSource::Person, Some(turn))? {
                    self.emit_summary(thread_id);
                    return Ok(INTERRUPTED);
                }
                // Its turn was no longer under way: it ended, or ends now.
                Ok(ENDED)
            }
        }
    }

    /// Fences Gateway-owned session `thread_id` for good (module doc). Fencing it again changes nothing more.
    pub fn fence_thread(&self, thread_id: &str) -> Result<()> {
        self.admit_control(thread_id)?;
        if !self.gateway_owned(thread_id) {
            return Err(NOT_OWNED_REFUSAL.into());
        }
        self.store().fence_thread(thread_id, now_ms())?;
        self.inner
            .gateway
            .fenced
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(thread_id.to_string());
        self.forget_turn_tokens(thread_id);
        let queued = self.store().queued_receipts(thread_id)?;
        for receipt in queued {
            self.take_out(thread_id, &receipt, FENCED)?;
        }
        self.stop_turn(thread_id, InterruptSource::Person)?;
        self.settle_cut(thread_id, FENCED);
        self.emit_summary(thread_id);
        Ok(())
    }

    /// Takes waiting input `receipt` out of session `thread_id`'s queue and gives it its last end, for `reason`. The
    /// running turn's id instead when the agent already has it; None once it is out.
    fn take_out(&self, thread_id: &str, receipt: &Receipt, reason: &str) -> Result<Option<String>> {
        let seq = receipt.turn_seq.unwrap_or_default();
        let live = self.live(thread_id);
        let place = live.as_ref().map_or(Place::Absent, |live| {
            let mut state = live.state();
            let at = (!state.done)
                .then(|| state.turns.iter().position(|turn| turn.seq == Some(seq)))
                .flatten();
            match at {
                Some(at) if state.turns[at].held.is_some() => {
                    state.turns.remove(at);
                    Place::TakenOut
                }
                Some(at) => Place::Running(state.turns[at].id.clone()),
                None => Place::Absent,
            }
        });
        if let Place::Running(turn_id) = &place {
            return Ok(Some(turn_id.clone()));
        }
        if matches!(place, Place::TakenOut) {
            self.release_message(thread_id, seq);
        }
        // Settled only while still waiting: a turn that took it in the meantime ends it itself.
        self.append_atomic(|store| match store.receipt(thread_id, &receipt.message_id)? {
            Some(waiting) if waiting.state == ReceiptState::Queued => {
                let at = now_ms();
                let cancel = store.append(thread_id, at, &WbEvent::QueueCancel { seq })?;
                let end = bot_turns::settle(store, thread_id, &waiting, reason, at)?;
                Ok(((), vec![cancel, end]))
            }
            _ => Ok(((), Vec::new())),
        })?;
        if let (Place::TakenOut, Some(live)) = (place, live) {
            self.resume_queue(thread_id, &live, false)?;
        }
        Ok(None)
    }
}
