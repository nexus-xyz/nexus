//! The prompt of a cloud machine's start that waits until the person signs its agent in.
//!
//! The wait is the person's, so it is no error and has no end of its own. The session shows it as an open prompt of kind
//! `signIn` (docs/protocol, "Turns and prompts"), and its row stays `starting`:
//!
//! - It opens with a `SignInWait` notice, and closes with an `ApprovalResolved` that has its request id: `allow` once
//!   the agent is signed in, `expired` when the start is stopped or fails. The notice names the agent and nothing else.
//! - It holds the machine for [`HOLDS`]. After that the machine may sleep, which cuts the start's turn as it cuts any
//!   turn. The prompt stays open in the log.
//! - The next start of the machine goes on with that turn ([`crate::restart_resume`]), up to a month later. No agent ran,
//!   so its message goes to the agent once. The new start takes over the open prompt with its id.
//! - A Stop while no agent runs closes it too ([`close_left`]).
//!
//! Only a session that a person started on a cloud machine has it. Elsewhere, for a linked session and for one that
//! Gateway owns, a wait ends at its limit, as an error that says what to do.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use crate::event::{Decision, NoticeKind, SessionAgent, StoredEvent, WbEvent};
use crate::sign_in_wait::{self, Asks, Start};
use crate::store::ThreadRecord;
use crate::{Live, StopReason, Workbench, now_ms};

/// How long a wait holds the machine, from when this run of the host began to wait ([`crate::Config::sign_in_holds`]).
pub(crate) const HOLDS: Duration = Duration::from_secs(15 * 60);

/// How the request id of such a prompt starts. A reader that keeps ids only knows by it that a sleep does not close it.
pub(crate) const ID: &str = "signin_";

/// The prompt that a run waits on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waits {
    request_id: String,
    /// Until when it holds the machine, epoch ms.
    holds_until: i64,
}

impl Waits {
    pub(crate) fn holds_until(&self) -> i64 {
        self.holds_until
    }
}

/// Until when a wait that begins now holds the machine, epoch ms.
fn from_now(workbench: &Workbench) -> i64 {
    let holds = i64::try_from(workbench.config().sign_in_holds.as_millis()).unwrap_or(i64::MAX);
    now_ms().saturating_add(holds)
}

/// A prompt that the log has open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Open {
    pub(crate) request_id: String,
    pub(crate) agent: SessionAgent,
    /// The notice that opened it.
    pub(crate) seq: i64,
}

/// The kinds of events that [`open`] reads.
const KINDS: &[&str] = &["notice", "approvalResolved"];

/// The sign-in prompt that `events` leave open. A session has one at most.
pub(crate) fn open(events: &[StoredEvent]) -> Option<Open> {
    open_in(events.iter().map(|stored| (stored.seq, &stored.event)))
}

/// [`open`], for events with their numbers.
pub(crate) fn open_in<'a>(events: impl IntoIterator<Item = (i64, &'a WbEvent)>) -> Option<Open> {
    let mut open: Option<Open> = None;
    for (seq, event) in events {
        match event {
            WbEvent::Notice {
                kind: Some(NoticeKind::SignInWait { request_id, agent }),
                ..
            } => {
                open = Some(Open {
                    request_id: request_id.clone(),
                    agent: *agent,
                    seq,
                });
            }
            WbEvent::ApprovalResolved { request_id, .. } => {
                open = open.filter(|open| open.request_id != *request_id);
            }
            _ => {}
        }
    }
    open
}

/// The end of prompt `request_id`.
pub(crate) fn closed(request_id: String, signed_in: bool) -> WbEvent {
    WbEvent::ApprovalResolved {
        request_id,
        decision: if signed_in { Decision::Allow } else { Decision::Expired },
        message: None,
    }
}

/// What the person signs in to for `agent`.
fn service(agent: SessionAgent) -> &'static str {
    match agent {
        SessionAgent::Codex => "ChatGPT",
        agent => crate::driver::label(agent),
    }
}

/// The run of a session whose start may ask the person to sign in.
struct Asker {
    workbench: Workbench,
    thread_id: String,
    live: Arc<Live>,
}

impl Asks for Asker {
    fn opens(&self, agent: SessionAgent) {
        open_for(&self.workbench, &self.thread_id, &self.live, agent);
    }

    fn signed_in(&self) {
        close(&self.workbench, &self.thread_id, &self.live, true);
    }
}

/// The start of the run `live` of `record`'s session, for its launch ([`within`]). A stop ends its waits. A prompt that an
/// earlier start left open is this run's from here on, unless it is for another agent.
pub(crate) fn start(workbench: &Workbench, record: &ThreadRecord, live: &Arc<Live>) -> Start {
    let id = &record.summary.id;
    let left = match left_open(workbench, id) {
        Ok(left) => left,
        Err(error) => {
            eprintln!("nexus-workbench: {id}: {error}");
            None
        }
    };
    let asks = workbench.config().machine_awake.is_some()
        && record.summary.parent_thread_id.is_none()
        && !crate::bot_turns::owned(&workbench.store(), id).unwrap_or(true);
    match left {
        Some(open) if asks && open.agent == live.agent => {
            let holds_until = from_now(workbench);
            let mut marks = live.marks();
            marks.goes_on(open.request_id.clone(), open.seq);
            marks.sign_in = Some(Waits {
                request_id: open.request_id,
                holds_until,
            });
        }
        Some(open) => log(workbench, id, live, closed(open.request_id, false)),
        None => {}
    }
    let stop = live.clone();
    Start {
        stopped: Arc::new(move || stop.state().stop.is_some()),
        asks: asks.then(|| {
            Arc::new(Asker {
                workbench: workbench.clone(),
                thread_id: id.clone(),
                live: live.clone(),
            }) as Arc<dyn Asks>
        }),
    }
}

/// Runs `launch` as part of `start`. One that starts needs no sign-in that an earlier start asked for.
pub(crate) async fn within<T, E>(start: Start, launch: impl Future<Output = Result<T, E>>) -> Result<T, E> {
    let asks = start.asks.clone();
    let launched = sign_in_wait::within(start, launch).await;
    if let (Some(asks), Ok(_)) = (asks, &launched) {
        asks.signed_in();
    }
    launched
}

fn open_for(workbench: &Workbench, thread_id: &str, live: &Live, agent: SessionAgent) {
    let holds_until = from_now(workbench);
    let request_id = {
        let state = live.state();
        let mut marks = live.marks();
        // An earlier start opened it.
        if marks.sign_in.is_some() || state.stop.is_some() {
            return;
        }
        let Some(turn) = state.turns.front() else {
            return;
        };
        let request_id = format!("{ID}{}", turn.id);
        marks.sign_in = Some(Waits {
            request_id: request_id.clone(),
            holds_until,
        });
        request_id
    };
    let row = NoticeKind::SignInWait { request_id, agent };
    let text = format!("Sign in to {} to start this session.", service(agent));
    log(workbench, thread_id, live, row.notice(text));
}

/// Closes the prompt that the run `live` waits on, if it has one.
pub(crate) fn close(workbench: &Workbench, thread_id: &str, live: &Live, signed_in: bool) {
    let waits = live.marks().sign_in.take();
    if let Some(waits) = waits {
        log(workbench, thread_id, live, closed(waits.request_id, signed_in));
    }
}

/// Whether a stop of Nexus ended the run `live` in its wait. The next start waits again, on the same prompt.
pub(crate) fn cut(live: &Live, stop: Option<StopReason>, had_turn: bool) -> bool {
    stop == Some(StopReason::Quit) && had_turn && live.marks().sign_in.is_some()
}

/// The run `live` ended: closes its prompt, unless the next start goes on with it.
pub(crate) fn ended(workbench: &Workbench, thread_id: &str, live: &Live, stop: Option<StopReason>, had_turn: bool) {
    if !cut(live, stop, had_turn) {
        close(workbench, thread_id, live, false);
    }
}

fn log(workbench: &Workbench, thread_id: &str, live: &Live, row: WbEvent) {
    match workbench.append_from(thread_id, live, row) {
        Ok(_) => workbench.emit_summary(thread_id),
        Err(error) => eprintln!("nexus-workbench: {thread_id}: {error}"),
    }
}

pub(crate) fn left_open(workbench: &Workbench, thread_id: &str) -> crate::Result<Option<Open>> {
    Ok(open(&workbench.reader().events_of_kinds(
        thread_id,
        KINDS,
        0,
        i64::MAX,
    )?))
}

/// The person stopped the session while no agent runs, or nothing goes on with its start: closes the prompt that the
/// start left open.
pub(crate) fn close_left(workbench: &Workbench, thread_id: &str) {
    if workbench.live(thread_id).is_some() {
        return;
    }
    let closed = left_open(workbench, thread_id).and_then(|left| match left {
        Some(open) => {
            workbench.append(thread_id, closed(open.request_id, false))?;
            workbench.emit_summary(thread_id);
            Ok(())
        }
        None => Ok(()),
    });
    if let Err(error) = closed {
        eprintln!("nexus-workbench: {thread_id}: {error}");
    }
}

#[cfg(test)]
#[path = "sign_in_prompt_tests.rs"]
mod tests;
