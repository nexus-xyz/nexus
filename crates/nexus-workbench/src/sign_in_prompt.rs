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
//! - A Stop while no agent runs closes it too ([`Workbench::close_left_sign_in`]).
//!
//! Only a session that a person started on a cloud machine has it. Elsewhere, for a linked session and for one that
//! Gateway owns, a wait ends at its limit, as an error that says what to do.

use std::sync::Arc;
use std::time::Duration;

use crate::event::{Decision, NoticeKind, SessionAgent, StoredEvent, WbEvent};
use crate::sign_in_wait::Asks;
use crate::store::ThreadRecord;
use crate::{Live, Result, Workbench, now_ms};

/// How long a wait holds the machine, from when this run of the host began to wait.
pub(crate) const HOLDS: Duration = Duration::from_secs(15 * 60);

/// How the request id of such a prompt starts. A reader that keeps ids only knows by it that a sleep does not close it.
pub(crate) const ID: &str = "signin_";

/// The prompt that a run waits on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waits {
    request_id: String,
    /// When this run began to wait, epoch ms.
    since: i64,
}

impl Waits {
    /// Until when it holds the machine, epoch ms.
    pub(crate) fn holds_until(&self) -> i64 {
        self.since
            .saturating_add(i64::try_from(HOLDS.as_millis()).unwrap_or(i64::MAX))
    }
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
struct Start {
    workbench: Workbench,
    thread_id: String,
    live: Arc<Live>,
}

impl Asks for Start {
    fn opens(&self, agent: SessionAgent) {
        self.workbench.open_sign_in(&self.thread_id, &self.live, agent);
    }

    fn signed_in(&self) {
        self.workbench.close_sign_in(&self.thread_id, &self.live, true);
    }
}

impl Workbench {
    /// Who hears that the start of `record`'s session waits for a sign-in. None: its waits have their limits. A prompt that
    /// an earlier start left open is this run's from here on, unless it is for another agent.
    pub(crate) fn sign_in_asks(&self, record: &ThreadRecord, live: &Arc<Live>) -> Option<Arc<dyn Asks>> {
        let id = &record.summary.id;
        let left = match self.left_open(id) {
            Ok(left) => left,
            Err(error) => {
                eprintln!("nexus-workbench: {id}: {error}");
                None
            }
        };
        let asks = self.config().machine_awake.is_some()
            && record.summary.parent_thread_id.is_none()
            && !crate::bot_turns::owned(&self.store(), id).unwrap_or(true);
        match left {
            Some(open) if asks && open.agent == live.agent => {
                live.marks().goes_on(open.request_id.clone(), open.seq);
                live.state().sign_in = Some(Waits {
                    request_id: open.request_id,
                    since: now_ms(),
                });
            }
            Some(open) => self.log_sign_in(id, live, closed(open.request_id, false)),
            None => {}
        }
        asks.then(|| {
            Arc::new(Start {
                workbench: self.clone(),
                thread_id: id.clone(),
                live: live.clone(),
            }) as Arc<dyn Asks>
        })
    }

    fn open_sign_in(&self, thread_id: &str, live: &Live, agent: SessionAgent) {
        let request_id = {
            let mut state = live.state();
            // An earlier start opened it.
            if state.sign_in.is_some() || state.stop.is_some() {
                return;
            }
            let Some(turn) = state.turns.front() else {
                return;
            };
            let request_id = format!("{ID}{}", turn.id);
            state.sign_in = Some(Waits {
                request_id: request_id.clone(),
                since: now_ms(),
            });
            request_id
        };
        let row = NoticeKind::SignInWait { request_id, agent };
        self.log_sign_in(
            thread_id,
            live,
            row.notice(format!("Sign in to {} to start this session.", service(agent))),
        );
    }

    /// Closes the prompt that the run `live` waits on, if it has one.
    pub(crate) fn close_sign_in(&self, thread_id: &str, live: &Live, signed_in: bool) {
        let waits = live.state().sign_in.take();
        if let Some(waits) = waits {
            self.log_sign_in(thread_id, live, closed(waits.request_id, signed_in));
        }
    }

    fn log_sign_in(&self, thread_id: &str, live: &Live, row: WbEvent) {
        match self.append_from(thread_id, live, row) {
            Ok(_) => self.emit_summary(thread_id),
            Err(error) => eprintln!("nexus-workbench: {thread_id}: {error}"),
        }
    }

    pub(crate) fn left_open(&self, thread_id: &str) -> Result<Option<Open>> {
        Ok(open(&self.reader().events_of_kinds(thread_id, KINDS, 0, i64::MAX)?))
    }

    /// The person stopped the session while no agent runs, or nothing goes on with its start: closes the prompt that the
    /// start left open.
    pub(crate) fn close_left_sign_in(&self, thread_id: &str) {
        if self.live(thread_id).is_some() {
            return;
        }
        let closed = self.left_open(thread_id).and_then(|left| match left {
            Some(open) => {
                self.append(thread_id, closed(open.request_id, false))?;
                self.emit_summary(thread_id);
                Ok(())
            }
            None => Ok(()),
        });
        if let Err(error) = closed {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
    }
}

#[cfg(test)]
#[path = "sign_in_prompt_tests.rs"]
mod tests;
