//! The person picked another plan login for a session, in a place this machine asks at each start of the agent. An agent
//! keeps the login it started on, so it has to start again. It never stops in a turn, unless the change says `now`: the
//! person asked for that, or disconnected the login, and no agent may go on with it.
//!
//! | The agent | What happens |
//! | --- | --- |
//! | Does not run | Nothing: its next start asks for the login. |
//! | Runs, with nothing to do | It stops now. The next message starts it again and resumes the conversation. |
//! | Is in a turn | It stops once the turn ends. A message that waits behind the turn goes to the new agent. |
//! | Left work in the background, a wake-up, or linked sessions at work | It stops with the next message sent after that work ends, or once nothing holds it. |

use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;

use crate::event::{ThreadSummary, Via};
use crate::idle_hold::{self, Hold};
use crate::{Live, LiveState, Result, StopReason, Workbench};

/// The login a run started on, and what it knows about another one picked while it ran.
#[derive(Default)]
pub(crate) struct RunLogin {
    /// The login folder this run started on (`LaunchRequest::account_dir`), so the plan it reports is kept for that
    /// login (`plan_tier`).
    pub(crate) folder: Option<PathBuf>,
    /// The person picked another plan login since this run started.
    pub(crate) picked: bool,
    /// The message that waited behind the last turn, which the next agent takes ([`crate::next_login_line`]).
    pub(crate) next: Option<i64>,
}

impl RunLogin {
    /// The person's Stop holds what waits, also when the agent stops for a new login already: that first reason stays
    /// on the run, so its end alone would not show the Stop.
    pub(crate) fn stops_for(&mut self, reason: StopReason) {
        if reason == StopReason::Stop {
            self.next = None;
        }
    }
}

/// Whether a session runs on the login that a pick changes: the plan sign-in of this machine, not an account the person
/// picked here, a saved server, or Nexus's own billing.
fn on_machine_login(summary: &ThreadSummary) -> bool {
    summary.via == Via::Subscription && summary.account.is_none() && summary.provider.is_none()
}

/// The person picked another account on this computer for the session ([`crate::ThreadPatch::account`]) than the one its
/// agent runs on.
pub(crate) fn other_account(summary: &ThreadSummary, live: &Live) -> bool {
    Workbench::plan_accounts(summary).is_some_and(|folders| folders.moves_running_session)
        && live.state().connection.selected_account != summary.account
}

/// What a session's agent does with a changed login.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    /// The session's next message runs on the login that counts now.
    pub active: bool,
    /// What the agent does first, on the old login. None when `active`.
    pub waits_for: Option<WaitsFor>,
}

/// What keeps an agent on the old login.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitsFor {
    /// A turn: the message after it runs on the new login.
    Turn,
    /// Work it left in the background, a wake-up, or linked sessions at work. Messages sent meanwhile run on the old one.
    Work,
}

/// Which agents a changed login ends, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ends {
    /// Those of the session's agent, between turns.
    BetweenTurns,
    /// Every one at once, also in a turn, with its work in the background and the agents it started. Messages that waited
    /// behind such a turn wait for the person.
    Now,
    /// As [`Ends::Now`], but only one that still runs on a login from before the last change. For a login that is gone, and
    /// that the session left before.
    OldNow,
}

/// Another login, or none, counts for session `thread_id` from now on, and for the other sessions of its agent that run
/// on this machine's plan sign-in. With [`Ends::Now`] an agent that fails to end holds back no other: the error comes
/// after all were asked.
pub fn changed(wb: &Workbench, thread_id: &str, ends: Ends) -> Result<Answer> {
    const ACTIVE: Answer = Answer {
        active: true,
        waits_for: None,
    };
    let now = ends != Ends::BetweenTurns;
    if now {
        // First: an agent that starts meanwhile must not find it. Also for a login that the session left: what the host
        // holds of the one that counts, it gets again.
        wb.inner.host.plan_login_gone();
    }
    // None: the agents of every maker. With `now` a session that can't be read is no reason to go on.
    let agent = if now {
        None
    } else {
        let asked = wb.record(thread_id)?.summary;
        if !on_machine_login(&asked) {
            return Ok(ACTIVE);
        }
        Some(asked.agent)
    };
    let mut failed = None;
    for (id, live) in wb.all_live() {
        let same = wb.record(&id).map_or(now, |record| {
            on_machine_login(&record.summary) && agent.is_none_or(|agent| record.summary.agent == agent)
        });
        if !same || (ends == Ends::OldNow && !live.state().login.picked) {
            continue;
        }
        live.state().login.picked = true;
        stop_idle(wb, &id, &live);
        if now && let Err(error) = end(wb, &id, &live) {
            eprintln!("nexus-workbench: {id}: {error}");
            failed.get_or_insert(error);
        }
    }
    if let Some(error) = failed {
        return Err(error);
    }
    let Some(live) = wb.live(thread_id) else {
        return Ok(ACTIVE);
    };
    let state = live.state();
    if !keeps_old(&state) {
        return Ok(ACTIVE);
    }
    Ok(Answer {
        active: false,
        waits_for: Some(if state.has_open_turn() || !state.turns.is_empty() {
            WaitsFor::Turn
        } else {
            WaitsFor::Work
        }),
    })
}

/// Ends the run `live` whatever it does, as a restart by the person does.
fn end(wb: &Workbench, thread_id: &str, live: &Live) -> Result<()> {
    if wb
        .live(thread_id)
        .is_some_and(|run| std::ptr::eq(Arc::as_ptr(&run), live))
    {
        wb.restart(thread_id)?;
    }
    Ok(())
}

/// The agent runs on a login the person changed since, and is not stopping yet.
pub(crate) fn keeps_old(state: &LiveState) -> bool {
    state.login.picked && state.can_send_input()
}

/// Stops an agent that runs on a login the person changed, when nothing would be lost with it.
pub(crate) fn stop_idle(wb: &Workbench, thread_id: &str, live: &Live) {
    let facts = wb.facts(thread_id, live, &wb.lease());
    if facts.new_login && matches!(idle_hold::hold(facts, wb.config().idle_after), Hold::Idle { .. }) {
        // Checks again, under the lock, that the agent has nothing to do.
        stop(wb, thread_id, live, StopReason::Idle);
    }
}

/// Whether the message that waits next goes to a new agent: its turn would run on the old login. A turn that is not the
/// person's, and work in the background, go on first. [`hand_over`] then stops this agent.
/// A message being rewritten pauses the queue first (`queue_hold.rs`). One behind it can be, and keeps its mark.
pub(crate) fn leaves_next(state: &mut LiveState) -> bool {
    let free = keeps_old(state) && state.background.is_empty() && state.owed == 0;
    state.login.next = state
        .turns
        .front()
        .filter(|turn| free && turn.held.is_some() && turn.person_input)
        .and_then(|turn| turn.seq);
    state.login.next.is_some()
}

/// Stops an agent whose next message goes to a new one, before anything else reaches it. False: it goes on.
pub(crate) fn hand_over(wb: &Workbench, thread_id: &str, live: &Live) -> bool {
    let leaves = live.state().login.next.is_some();
    if leaves {
        stop(wb, thread_id, live, StopReason::Move);
    }
    leaves
}

/// Stops the run `live` of session `thread_id`, unless another run took its place.
fn stop(wb: &Workbench, thread_id: &str, live: &Live, reason: StopReason) {
    if let Some(run) = wb.live(thread_id).filter(|run| std::ptr::eq(Arc::as_ptr(run), live)) {
        wb.stop_live(&run, reason, None);
    }
}
