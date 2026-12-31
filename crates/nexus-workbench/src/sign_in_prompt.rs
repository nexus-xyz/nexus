//! The prompt of a cloud machine's start that waits until the person signs its agent in.
//!
//! The wait is the person's, so it is no error and has no end of its own. The session shows it as an open prompt of kind
//! `signIn` (docs/protocol, "Turns and prompts"), and its row stays `starting`:
//!
//! - It opens with a `SignInWait` notice, and closes with an `ApprovalResolved` that has its request id: `allow` once
//!   the agent is signed in, `expired` when the start is stopped or fails. The notice names the agent and nothing else.
//! - From when it opens, the start goes on by itself ([`run`]): the call that asked for it answers, so nothing but the
//!   prompt waits for the person.
//! - It holds the machine for [`HOLDS`] from when it opened, and again when somebody wakes the machine. After that the
//!   machine may sleep, which cuts the start's turn as it cuts any turn. The prompt stays open in the log. A wake for a
//!   scheduled run gives it no new time ([`holds_after_a_wake`]).
//! - The next start of the machine goes on with that turn ([`crate::restart_resume`]), up to a month later. No agent ran,
//!   so its message goes to the agent once. The new start takes over the open prompt with its id.
//! - A Stop while no agent runs closes it too ([`close_left`]).
//!
//! Only a session that a person started on a cloud machine has it. Elsewhere, for a linked session, for one that Gateway
//! owns and for a turn that another session's message or result starts, a wait ends at its limit, as an error that says
//! what to do.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use nexus_task::Boxed;
use tokio::sync::Notify;

use crate::event::{Decision, NoticeKind, SessionAgent, StoredEvent, WbEvent};
use crate::sign_in_wait::{self, Asks, Start};
use crate::store::ThreadRecord;
use crate::{
    AdmittedExecution, Live, Say, StartKind, StartTurn, StopReason, Workbench, gateway_owned, now_ms, start_timing,
};

/// How long a wait holds the machine, from when its prompt opened or somebody woke the machine
/// ([`crate::Config::sign_in_holds`]).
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

/// Until when a wait holds the machine that has its time from `since` on, epoch ms.
fn holds_from(workbench: &Workbench, since: i64) -> i64 {
    let holds = i64::try_from(workbench.config().sign_in_holds.as_millis()).unwrap_or(i64::MAX);
    since.saturating_add(holds)
}

/// Until when a prompt that opened at `opened` holds the machine after a wake at `now`. A machine that wakes close to the
/// time of a scheduled run woke for the run: the person did not come, so the prompt has what is left of its first time.
/// The run holds the machine itself ([`crate::lease::Work::Schedule`]).
fn holds_after_a_wake(workbench: &Workbench, opened: i64, now: i64) -> i64 {
    let soon = now.saturating_add(crate::lease::SCHEDULE_AHEAD.as_millis() as i64);
    let for_a_run = workbench.next_wake_at(now).is_some_and(|at| at <= soon);
    holds_from(workbench, if for_a_run { opened } else { now })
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

tokio::task_local! {
    /// Told when the start's prompt opens. Unset for a start that nobody lets go on by itself.
    static OPENED: Arc<Notify>;
}

/// [`Workbench::start`], until the run started or its prompt opened. From then on the start goes on by itself: a failure
/// after that is in the session's log, as every failed launch is.
pub(crate) async fn run(
    workbench: &Workbench,
    record: ThreadRecord,
    first: Say,
    seq: i64,
    turn: StartTurn,
    admitted: Option<&AdmittedExecution>,
) -> crate::Result<bool> {
    // The sender of such a message waits for how its start ends, so it never asks.
    if !matches!(turn.kind, StartKind::Person | StartKind::Linked) {
        return nexus_task::boxed(|| workbench.start(record, first, seq, turn, 0, admitted)).await;
    }
    let id = record.summary.id.clone();
    let opened = Arc::new(Notify::new());
    let mut start = whole(
        workbench.clone(),
        record,
        first,
        seq,
        turn,
        admitted.cloned(),
        opened.clone(),
    );
    tokio::select! {
        biased;
        started = &mut start => return started,
        () = opened.notified() => {}
    }
    nexus_task::spawn(async move {
        if let Err(error) = start.await {
            eprintln!("nexus-workbench: {id}: the start that waited for a sign-in failed: {error}");
        }
    });
    Ok(true)
}

/// The start as one future that another task may finish. It keeps the timing and the origin of the call that began it.
/// Not an `async fn`: a start can lead to another one, and the compiler needs a named type to stop at.
fn whole(
    workbench: Workbench,
    record: ThreadRecord,
    first: Say,
    seq: i64,
    turn: StartTurn,
    admitted: Option<AdmittedExecution>,
    opened: Arc<Notify>,
) -> Boxed<'static, crate::Result<bool>> {
    let start =
        nexus_task::boxed(move || async move { workbench.start(record, first, seq, turn, 0, admitted.as_ref()).await });
    let start: Boxed<'static, _> = Box::pin(OPENED.scope(opened, start));
    let start: Boxed<'static, _> = match start_timing::current() {
        Some(timing) => Box::pin(timing.scope(start)),
        None => start,
    };
    match gateway_owned::origin() {
        Some(origin) => Box::pin(gateway_owned::scoped(origin, start)),
        None => start,
    }
}

/// The run of a session whose start may ask the person to sign in.
struct Asker {
    workbench: Workbench,
    thread_id: String,
    live: Arc<Live>,
    opened: Arc<Notify>,
}

impl Asks for Asker {
    fn opens(&self, agent: SessionAgent) {
        open_for(&self.workbench, &self.thread_id, &self.live, agent);
        self.opened.notify_one();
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
    let may_ask = workbench.config().machine_awake.is_some()
        && record.summary.parent_thread_id.is_none()
        && !crate::bot_turns::owned(&workbench.store(), id).unwrap_or(true);
    let opened = OPENED.try_with(Clone::clone).ok().filter(|_| may_ask);
    match left {
        Some((open, opened_at)) if opened.is_some() && open.agent == live.agent => {
            let holds_until = holds_after_a_wake(workbench, opened_at, now_ms());
            let mut marks = live.marks();
            marks.goes_on(open.request_id.clone(), open.seq);
            marks.sign_in = Some(Waits {
                request_id: open.request_id,
                holds_until,
            });
        }
        Some((open, _)) => log(workbench, id, live, closed(open.request_id, false)),
        None => {}
    }
    let stop = live.clone();
    Start {
        stopped: Arc::new(move || stop.state().stop.is_some()),
        asks: opened.map(|opened| {
            Arc::new(Asker {
                workbench: workbench.clone(),
                thread_id: id.clone(),
                live: live.clone(),
                opened,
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
    let holds_until = holds_from(workbench, now_ms());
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
    log(
        workbench,
        thread_id,
        live,
        row.notice(nexus_protocol::prompt_events::sign_in_summary(agent)),
    );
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

/// The prompt that the session's log has open, and when it opened (epoch ms).
pub(crate) fn left_open(workbench: &Workbench, thread_id: &str) -> crate::Result<Option<(Open, i64)>> {
    let events = workbench.reader().events_of_kinds(thread_id, KINDS, 0, i64::MAX)?;
    Ok(open(&events).and_then(|open| {
        let at = events.iter().find(|stored| stored.seq == open.seq)?.at;
        Some((open, at))
    }))
}

/// The person stopped the session while no agent runs, or nothing goes on with its start: closes the prompt that the
/// start left open.
pub(crate) fn close_left(workbench: &Workbench, thread_id: &str) {
    if workbench.live(thread_id).is_some() {
        return;
    }
    let closed = left_open(workbench, thread_id).and_then(|left| match left {
        Some((open, _)) => {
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
