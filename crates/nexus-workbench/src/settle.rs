//! A message sent while the session's agent stops waits for that agent to leave, then starts the next one
//! (`Workbench::settle`). A stop that runs past its own deadline is ended with SIGKILL, and the message keeps waiting,
//! so the person never has to send it again.
//!
//! `Workbench::begin_turn_if` records every turn. A run's first turn belongs to the message that started it, so it
//! refuses another message until then, and that message waits here too.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::*;

/// How long a stop may take by itself: the stop's own grace, its SIGTERM grace, and a second to spare.
const STOP_WAIT: Duration = Duration::from_secs(process::GRACE.as_secs() + process::TERM_GRACE.as_secs() + 1);
/// After the kill: the output drain, and a few seconds for Gateway to hear the session ended.
const KILL_WAIT: Duration = Duration::from_secs(process::DRAIN.as_secs() + 5);

/// What a settle does at one look while the old agent is still there.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Wait,
    Kill,
    GiveUp,
}

/// The step at `waited` since the settle began, with `killed` telling whether the kill went already.
pub(crate) fn step(waited: Duration, killed: bool) -> Step {
    if !killed {
        if waited < STOP_WAIT { Step::Wait } else { Step::Kill }
    } else if waited < STOP_WAIT + KILL_WAIT {
        Step::Wait
    } else {
        Step::GiveUp
    }
}

/// What a settle waited for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    /// Nothing.
    AtOnce,
    /// The first turn of a run that only started. The run has it now, or it ended.
    Opened,
    /// The old agent, which has left.
    Left,
}

impl Workbench {
    /// Waits until the session's agent, if it is stopping or ending, has left: a message must reach a fresh agent,
    /// not the closed input of one on its way out, nor start one while the old run still writes its last events.
    /// A run that only starts is waited for until its first message has its turn, so another goes behind it.
    pub(crate) async fn settle(&self, thread_id: &str) -> Result<Settled> {
        let mut settled = Settled::AtOnce;
        let began = Instant::now();
        while self.live(thread_id).is_some_and(|live| {
            let state = live.state();
            state.starts_with.is_some() && state.can_send_input()
        }) {
            if began.elapsed() >= STOP_WAIT {
                return Err("The agent did not start. Quit and reopen Nexus, then send the message again.".into());
            }
            settled = Settled::Opened;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let Some(old) = self.live(thread_id).filter(|live| !live.state().can_send_input()) else {
            return Ok(settled);
        };
        let began = Instant::now();
        let mut killed = false;
        while self.live(thread_id).is_some_and(|live| Arc::ptr_eq(&live, &old)) {
            match step(began.elapsed(), killed) {
                Step::Wait => {}
                Step::Kill => {
                    let (pid, reaped) = {
                        let state = old.state();
                        (state.pid, state.reaped)
                    };
                    // A reaped pid is never signalled: another process may have its number now.
                    if !reaped {
                        process::kill(pid);
                    }
                    killed = true;
                }
                Step::GiveUp => {
                    return Err("The agent did not stop. Quit and reopen Nexus, then send the message again.".into());
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Ok(Settled::Left)
    }
}

/// Where every turn is recorded.
impl Workbench {
    /// Records a new turn, for `message`: what to say and its `User` event's number (none: a turn the agent started
    /// itself). The first starts now. A person's follow-up joins the active turn at the next agent step.
    /// Explicitly queued messages wait for the previous turn and support editing, cancellation and "Send now".
    /// False, recording nothing, when the run is
    /// ending, or (for the person's message, `user`) stopping: the message waits for the next run instead.
    /// `person`: the message is the person's (`Turn::person`). A linked session's message or a result to a halted
    /// session is refused, recording nothing; the turn of the person's own message clears the halt when it begins
    /// ([`linked::halts`]).
    pub(crate) fn begin_turn(
        &self,
        thread_id: &str,
        live: &Live,
        user: bool,
        message: Option<(Say, i64)>,
        person: bool,
        cause: steered_notices::TurnCause<'_>,
    ) -> Result<bool> {
        let (say, seq) = message.unzip();
        self.begin_turn_if(thread_id, live, user, say, seq, person, |_| true, cause)
    }

    /// [`Workbench::begin_turn`] for a message that never waits behind another (a linked session's results): false,
    /// recording nothing, unless the run is idle (`LiveState::idle`), checked in the same hold that records the turn.
    pub(crate) fn begin_idle_turn(
        &self,
        thread_id: &str,
        live: &Live,
        say: Say,
        seq: i64,
        turn: &StartTurn,
    ) -> Result<bool> {
        self.begin_turn_if(
            thread_id,
            live,
            true,
            Some(say),
            Some(seq),
            false,
            |state| state.idle() && self.inbox_turn_admitted(thread_id, seq, turn),
            turn.cause(),
        )
    }

    /// [`Workbench::begin_turn`], where `say` may have no `User` event (`seq`: none), as a compaction has none.
    ///
    /// The first turn's `say` goes in line for the agent (`LiveState::line_up`) in the same hold of the lock that
    /// records the turn. A follow-up sent from then on sees the turn, joins it and lines up behind `say`, so it never
    /// reaches the agent before the message that started the turn.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin_turn_if(
        &self,
        thread_id: &str,
        live: &Live,
        user: bool,
        say: Option<Say>,
        seq: Option<i64>,
        person: bool,
        admit: impl FnOnce(&LiveState) -> bool,
        cause: steered_notices::TurnCause<'_>,
    ) -> Result<bool> {
        use steered_notices::TurnCause;
        // The person's message has its turn's id from when it was logged (turn_results.rs).
        let turn_id = seq
            .filter(|_| person)
            .and_then(|seq| self.unused_turn_id(thread_id, seq))
            .unwrap_or_else(|| format!("turn_{}", short_id()));
        let setup_authority = match cause {
            TurnCause::DriverInput(authority) | TurnCause::DeferredInput(authority) => authority.cloned(),
            TurnCause::Message(turn) => turn.setup_authority.clone(),
            _ => (person && seq.is_some())
                .then(app_actions::setup_rights::direct_input)
                .flatten(),
        };
        // Nexus's notice (`steer_notice`): logged as a `Notice` once a turn took it, before the agent gets it. A refused
        // one leaves no row, and the agent's first events come after it.
        let notice_text = match (&say, person, seq) {
            (
                Some(Say::Steer {
                    text, person: false, ..
                }),
                false,
                None,
            ) => Some(text.clone()),
            _ => None,
        };
        let notice_kind = match cause {
            TurnCause::Notice(_, kind) => kind,
            _ => None,
        };
        // A failed write costs only the row: the agent still gets the notice, so the caller must not send it again.
        let log_notice = || {
            if let Some(text) = &notice_text
                && let Err(error) = self.append_from(
                    thread_id,
                    live,
                    WbEvent::Notice {
                        text: crate::nexus_note::words(text).to_string(),
                        kind: notice_kind.cloned(),
                        audience: None,
                    },
                )
            {
                eprintln!("nexus-workbench: {thread_id}: {error}");
            }
        };
        let mut cleared_halt = false;
        // The person's message that goes ahead of the kept ones: the log says it waits no more.
        let mut ahead = None;
        // The person's message and the kept one it goes before, when the turn they stopped has yet to end.
        let mut before_kept = None;
        let turn_order = live.turn_order();
        let (first, first_in_line, steering, parked) = {
            let mut state = live.state();
            if user && matches!(cause, TurnCause::Message(turn) if next_login_line::held(self, thread_id, turn)) {
                return Err(next_login_line::HELD.into());
            }
            // It was let in when it was sent into the turn before: its own turn is only another way to the agent.
            let let_in = matches!(cause, TurnCause::DeferredInput(_) | TurnCause::QueuedNotice(_));
            // While its agent is replaced it stays in line too: the process that runs is the old one.
            if (!let_in && self.admission_closed().is_some()) || agent_replacing::ends(self, live, &state) {
                return Ok(false);
            }
            if !let_in && self.shutting_down() && user {
                return Err(linked::inbox::QUIT.into());
            }
            if state.starts_with.is_some_and(|first| seq != Some(first)) {
                return Ok(false);
            }
            // The first turn of a launch still needs a log row if Stop wins before the process starts.
            if state.done || (user && !state.can_send_input()) || (state.reaped && say.is_some()) || !admit(&state) {
                return Ok(false);
            }
            if !person && seq.is_some() && state.steered_notices.holds() {
                return Ok(false);
            }
            // A linked session's message or a result to a halted session: refused under the lock Interrupt writes its
            // halt under ([`linked::halts`]).
            if user
                && !person
                && say.is_some()
                && let Some(refusal) = self.message_refusal(thread_id)
            {
                return Err(refusal.into());
            }
            if !person && matches!(say, Some(Say::Steer { .. })) && state.blocks_linked_steer() {
                return Ok(false);
            }
            let steered_notices::Admission {
                park_message,
                has_open_turn,
                continues_notice,
                first,
                steerable,
            } = steered_notices::admission(&state, person && seq.is_some(), cause);
            // The person's queue holds only the person's messages. Another session's waits in the inbox
            // (`linked::inbox`), so no queue control of the person's can send, edit or reorder it.
            if let Some(Say::LinkedSteer { seq, .. }) = &say
                && !state.linked_steer_current(*seq)
            {
                return Ok(false);
            }
            let joins_turn = steerable && matches!(say, Some(Say::Steer { .. } | Say::LinkedSteer { .. }));
            if !first && !person && seq.is_some() && say.is_some() && !joins_turn {
                debug_assert!(
                    !matches!(say, Some(Say::User { .. })),
                    "a message that is not the person's must not wait in their queue"
                );
                return Err(linked::inbox::NOT_QUEUED.into());
            }
            state.starts_with = None;
            state.last_activity = Instant::now();
            // The turn Claude Code owes after a background sub-agent ended is one it starts itself; a message's turn
            // takes in whatever it was to answer. A compaction has no `User` event: it is not a message. Nexus's notice
            // (`steer_notice`) has none either, but it is one.
            let message = seq.is_some() || matches!(say, Some(Say::Steer { .. }));
            if !park_message {
                state.owed = if message { 0 } else { state.owed.saturating_sub(1) };
            }
            if first && person && seq.is_some() {
                cleared_halt = self.person_turn_begins(thread_id);
                ahead = seq.filter(|_| self.kept(thread_id, Some(&state)).is_ok_and(|kept| !kept.is_empty()));
            }
            // The person goes on, or Nexus does for them: the kept messages wait behind this turn again.
            let goes_on = matches!(cause, TurnCause::Message(turn) if turn.goes_on);
            // The person stopped the turn under way, and it has yet to end. Their message goes next, not into it.
            let after_stop =
                person && goes_on && has_open_turn && state.turns.front().is_some_and(|turn| turn.stopped_by_person);
            let steerable = steerable && !after_stop && (!person || live.takes_a_steer);
            if goes_on && !after_stop {
                self.take_back_line(thread_id, &mut state)?;
            }
            // It goes past a message that the person holds: the log says so as its turn starts.
            let passes = !first && person && seq.is_some() && self.keeps_a_held_one(thread_id, &state)?;
            match (first, person, seq, say) {
                (_, _, seq, Some(say @ Say::LinkedSteer { .. })) => {
                    let first_in_line = state.line_up(seq, say);
                    (false, first_in_line, None, None)
                }
                (false, person, Some(seq), Some(Say::Steer { text, images, .. }))
                    if steerable
                        && !state
                            .turns
                            .front()
                            .is_some_and(|turn| turn.phase == TurnPhase::ResultReady) =>
                {
                    if person {
                        cleared_halt = self.person_turn_begins(thread_id);
                    }
                    if let Some(turn) = state.turns.front_mut() {
                        turn.person |= person;
                        turn.restrict_setup(setup_authority.as_ref());
                        turn.watch_turn = false;
                        turn.spontaneous = false;
                    }
                    let source = if person {
                        SteerSource::Person
                    } else {
                        SteerSource::Linked
                    };
                    state.steering.insert(seq, source);
                    let first_in_line = state.line_up(
                        Some(seq),
                        Say::Steer {
                            text,
                            images,
                            person,
                            setup_authority,
                        },
                    );
                    (false, None, Some((seq, first_in_line)), None)
                }
                // A notice joins the running turn without opening a new turn or changing the person's halt.
                (false, false, None, Some(say @ Say::Steer { .. })) if steerable || continues_notice => {
                    if let (TurnCause::Notice(kind, row), Some(text)) = (cause, &notice_text) {
                        let source = state
                            .turns
                            .front()
                            .filter(|_| has_open_turn)
                            .map(|turn| turn.id.clone());
                        state
                            .steered_notices
                            .push(text.clone(), kind, row.cloned(), source, Instant::now());
                    }
                    let first_in_line = state.line_up(None, say);
                    (false, first_in_line, None, None)
                }
                (_, _, seq, say) => {
                    let say = say.map(|say| match say {
                        Say::Steer { text, images, .. } => Say::User { text, images },
                        say => say,
                    });
                    let phase = if say.is_some() {
                        TurnPhase::Waiting
                    } else {
                        TurnPhase::Active
                    };
                    let (now, held) = if first { (say, None) } else { (None, say) };
                    let waited = held.is_some();
                    let notice = matches!(cause, TurnCause::QueuedNotice(_));
                    let watch_turn = (first || notice) && state.steered_notices.opened(cause, &turn_id);
                    let turn = Turn {
                        id: turn_id.clone(),
                        phase,
                        seed_prompt: (seq.is_some() && !matches!(cause, TurnCause::NativeCommand))
                            || matches!(cause, TurnCause::DriverInput(_)),
                        started: Instant::now(),
                        stopping: false,
                        stopped_by_person: false,
                        held,
                        editing: false,
                        seq,
                        person_input: person,
                        person,
                        setup_authority,
                        notice,
                        watch_turn,
                        started_by_agent: matches!(cause, TurnCause::Own),
                        spontaneous: matches!(cause, TurnCause::Own),
                        parked: park_message || passes,
                        waited,
                        after_stop,
                    };
                    if first {
                        match cause {
                            TurnCause::Message(turn) if turn.kind == StartKind::Inbox => state.results_next = true,
                            TurnCause::Message(turn) if turn.kind == StartKind::ChildResult => {
                                state.results_next = false;
                            }
                            _ => {}
                        }
                        state.paused = false;
                        state.turns.push_front(turn);
                    } else if (notice || matches!(cause, TurnCause::DriverInput(_)))
                        && let Some(at) = state.turns.iter().position(|turn| turn.held.is_some())
                    {
                        state.turns.insert(at, turn);
                    } else {
                        state.paused |= park_message && !has_open_turn;
                        state.turns.push_back(turn);
                        if after_stop {
                            let behind = state.turns.len();
                            self.take_back_line(thread_id, &mut state)?;
                            before_kept = seq.zip(state.turns.get(behind).and_then(|turn| turn.seq));
                        }
                    }
                    if first && notice {
                        state.notice_due = Some(turn_id.clone());
                    }
                    // In line before the lock is released: a follow-up that sees this turn goes after it.
                    let first_in_line = now.and_then(|say| state.line_up(seq, say));
                    (first, first_in_line, None, seq.filter(|_| park_message))
                }
            }
        };
        if !first {
            // It waits in line only now, after its event: an app that read the log in between saw no message wait.
            self.inner
                .host
                .moved(session_feed::Moved::Session(thread_id.to_owned()));
        }
        if let Some((seq, kept)) = before_kept {
            let before = Some(kept);
            self.append_from(thread_id, live, WbEvent::QueueMove { seq, before })?;
        }
        if let Some(seq) = parked
            && let Err(error) = self.append_from(thread_id, live, WbEvent::QueueNoticeHold { seq, held: true })
        {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
        let started = first.then(|| {
            if let Some(seq) = ahead {
                self.append_from(thread_id, live, WbEvent::QueueNoticeHold { seq, held: false })?;
            }
            self.append_turn(
                thread_id,
                Some(live),
                WbEvent::TurnStart { turn_id },
                crate::bot_turns::TurnHint::Start { seq },
            )
        });
        // Before a Stop can take it out of the line again (`kept_line`): its row that says it waits comes after this one.
        let steering =
            steering.map(|(seq, first_in_line)| (self.append(thread_id, WbEvent::QueueSteer { seq }), first_in_line));
        drop(turn_order);
        if notice_text.is_some() {
            self.arm_notice_expiry(thread_id, live);
        }
        if cleared_halt {
            self.arm_live_result_resume(thread_id, live);
        }
        if let Some((logged, first_in_line)) = steering {
            let sent = first_in_line.map_or(Ok(()), |owner| self.send_lined_up(thread_id, live, owner));
            logged?;
            sent?;
        }
        if let Some(started) = started {
            // Sent even when the log write fails: left at the front of the line, it would hold every later message
            // back.
            let started = started.and_then(|_| self.refresh_status(thread_id, live));
            log_notice();
            let sent = first_in_line.map_or(Ok(()), |owner| self.send_lined_up(thread_id, live, owner));
            let outcome = started.and(sent);
            if !person && seq.is_some() {
                // The run owns the carrier now. A recording error must not send the same input again.
                if let Err(error) = outcome {
                    eprintln!("nexus-workbench: {thread_id}: {error}");
                }
            } else {
                outcome?;
            }
        } else {
            log_notice();
            if let Some(owner) = first_in_line {
                self.send_lined_up(thread_id, live, owner)?;
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_past_its_deadline_is_killed_and_the_message_keeps_waiting() {
        assert_eq!(step(Duration::ZERO, false), Step::Wait);
        assert_eq!(step(STOP_WAIT - Duration::from_millis(1), false), Step::Wait);
        // The old settle refused the message here.
        assert_eq!(step(STOP_WAIT, false), Step::Kill);
        assert_eq!(step(STOP_WAIT, true), Step::Wait);
        assert_eq!(step(STOP_WAIT + KILL_WAIT - Duration::from_millis(1), true), Step::Wait);
    }

    #[test]
    fn a_process_that_outlives_its_kill_ends_the_wait() {
        assert_eq!(step(STOP_WAIT + KILL_WAIT, true), Step::GiveUp);
    }
}
