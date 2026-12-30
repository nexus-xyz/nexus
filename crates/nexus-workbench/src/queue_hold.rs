//! The queue holds while the person rewrites a queued message. Edit on a queued row holds it (`Workbench::queue_hold`);
//! Save (`queue_edit`) or Cancel lets it go. While any queued message is being rewritten, a turn that ends starts no
//! queued message: the run pauses with its queue intact, shown as idle, so the old text never goes out mid-edit. Once
//! no message is being rewritten, or the person sends one now, the first queued message starts as it would have at
//! the turn's end.
//!
//! A paused run has no turn under way: a follow-up sent meanwhile waits in the queue behind the others, an Interrupt
//! has nothing to stop, and a linked session's results wait as they do behind any queued message.

use std::time::Instant;

use crate::bot_turns::TurnHint;
use crate::event::WbEvent;
use crate::{Live, LiveState, Result, Workbench, new_login, next_login_line};

/// Whether queued input waits for a rewrite or an agent's notice follow-up.
pub(crate) fn parks(state: &LiveState) -> bool {
    state.can_send_input()
        && state.turns.front().is_some_and(|turn| turn.held.is_some())
        && (state.steered_notices.holds() || state.turns.iter().any(|turn| turn.editing))
}

pub(crate) fn can_submit_command(state: &LiveState) -> bool {
    state.can_send_input() && (state.idle() || state.steered_notices.holds())
}

/// Record queued inputs parked at the end of the source turn.
pub(crate) fn mark_notice_hold(state: &mut LiveState) -> Vec<i64> {
    state
        .turns
        .iter_mut()
        .filter_map(|turn| {
            let seq = turn
                .seq
                .filter(|_| turn.person && turn.held.is_some() && !turn.parked)?;
            turn.parked = true;
            Some(seq)
        })
        .collect()
}

/// Puts the queued input at `at` first among the waiting messages. It stays behind the turn under way and the turns
/// reserved for input the agent already has: those run first.
pub(crate) fn to_next(state: &mut LiveState, at: usize) {
    let first = state.turns.iter().position(|turn| turn.held.is_some());
    to_position(state, at, first.unwrap_or(at));
}

fn to_position(state: &mut LiveState, at: usize, position: usize) {
    if let Some(mut turn) = state.turns.remove(at) {
        turn.editing = false;
        state.turns.insert(position, turn);
    }
}

pub(crate) fn to_front(state: &mut LiveState, at: usize) {
    to_position(state, at, 0);
}

impl Workbench {
    /// Moves the queued message numbered `seq` to just before the queued message `before`, or to the end of the queue
    /// when `before` is None. Both must still be waiting: the agent has neither yet.
    pub fn queue_move(&self, thread_id: &str, seq: i64, before: Option<i64>) -> Result<()> {
        if before == Some(seq) {
            return Ok(());
        }
        if self.move_kept(thread_id, seq, before)? {
            return Ok(());
        }
        let live = self.live(thread_id).ok_or("That message is no longer waiting.")?;
        // `before` can be one that the person holds outside the run: `seq` then goes before what follows that one.
        let kept = before.map(|before| self.is_kept(thread_id, before)).transpose()? == Some(true);
        let order = if kept { self.line_order(thread_id)? } else { Vec::new() };
        {
            let mut state = live.state();
            let from = Self::waiting(&mut state, seq)?;
            if let Some(before) = before.filter(|_| !kept) {
                Self::waiting(&mut state, before)?;
            }
            let Some(turn) = state.turns.remove(from) else {
                return Ok(());
            };
            let waits = state.turns.iter().map(|turn| turn.seq.filter(|_| turn.held.is_some()));
            let to = match before {
                Some(before) if kept => crate::kept_line::place(&order, waits, before),
                before => before.and_then(|before| waits.into_iter().position(|waits| waits == Some(before))),
            };
            match to {
                Some(to) => state.turns.insert(to, turn),
                None => state.turns.push_back(turn),
            }
        }
        self.append(thread_id, WbEvent::QueueMove { seq, before })?;
        Ok(())
    }

    /// The person holds the queued message numbered `seq` (`on`), as while they rewrite it, or no longer. In a run, the
    /// queue holds with it. Paused, it moves on once no message is held. The hold itself outlives the run
    /// ([`crate::kept_line`]).
    pub fn queue_hold(&self, thread_id: &str, seq: i64, on: bool) -> Result<()> {
        if self.is_kept(thread_id, seq)? {
            if !on {
                return self.done_with(thread_id, seq);
            }
            next_login_line::rewrite(self, thread_id, seq, true);
            return self.hold_message(thread_id, seq, true).map(drop);
        }
        let live = self.live(thread_id).ok_or("That message is no longer waiting.")?;
        {
            let mut state = live.state();
            let at = Self::waiting(&mut state, seq)?;
            state.turns[at].editing = on;
        }
        self.hold_message(thread_id, seq, on)?;
        // No event says it, and an app that watches the queue shows it.
        self.inner
            .host
            .moved(crate::session_feed::Moved::Session(thread_id.to_owned()));
        self.resume_queue(thread_id, &live, false)
    }

    /// A paused queue moves on: its first message starts, unless a message is still being rewritten (`force`: the
    /// person sent the first one now). With nothing left in it, the run is idle.
    pub(crate) fn resume_queue(&self, thread_id: &str, live: &Live, force: bool) -> Result<()> {
        let turn_order = live.turn_order();
        let (turn_id, seq, first, cleared_halt, released) = {
            let mut state = live.state();
            if !state.paused || !state.can_send_input() || state.steered_notices.holds() {
                return Ok(());
            }
            if !force && state.turns.iter().any(|turn| turn.editing) {
                return Ok(());
            }
            // The next agent takes it: this one runs on a login the person changed (`new_login`).
            if new_login::leaves_next(&mut state) {
                drop(state);
                drop(turn_order);
                new_login::hand_over(self, thread_id, live);
                return Ok(());
            }
            state.paused = false;
            let Some(turn) = state.turns.front_mut() else {
                drop(state);
                drop(turn_order);
                // The person's queue is empty: the inbox may go (`linked::inbox`).
                self.poke_inbox(thread_id);
                return self.refresh_status(thread_id, live);
            };
            turn.started = Instant::now();
            let (turn_id, seq, held, person) = (turn.id.clone(), turn.seq, turn.held.take(), turn.person);
            // The person's message begins its turn, as at a turn's end: an Interrupt since it was sent holds no longer.
            let released = seq.filter(|_| turn.parked);
            if released.is_some() {
                state.owed = 0;
            }
            let cleared_halt = person && self.person_turn_begins(thread_id);
            let first = held.and_then(|say| state.line_up(seq, say));
            (turn_id, seq, first, cleared_halt, released)
        };
        // Sent even when the log write fails: left at the front of the line, it would hold every later message back.
        let started = (|| -> Result<_> {
            if let Some(seq) = released {
                self.append_from(thread_id, live, WbEvent::QueueNoticeHold { seq, held: false })?;
            }
            self.append_turn(
                thread_id,
                Some(live),
                WbEvent::TurnStart { turn_id },
                TurnHint::Start { seq },
            )
        })();
        drop(turn_order);
        if cleared_halt {
            self.arm_live_result_resume(thread_id, live);
        }
        let started = started.and_then(|_| self.refresh_status(thread_id, live));
        let sent = first.map_or(Ok(()), |owner| self.send_lined_up(thread_id, live, owner));
        started?;
        sent
    }
}

#[cfg(test)]
mod tests;
