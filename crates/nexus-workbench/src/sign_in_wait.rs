//! A start that waits until the person signed an agent in, on the machine or from their own app ([`until_signed_in`]).
//! That time is the person's, not the machine's, so it is a part of its own in the start's timing
//! ([`crate::start_timing`], [`crate::first_action::StartTimes`]), and the service's log says when it begins and how
//! it ended:
//!
//! `nexus-host: Codex waits for the person's sign-in`
//! `nexus-host: Codex waited 31.20 s for the person's sign-in: done`
//!
//! The lines name the agent and nothing else: no account, no code, no person. A wait ends as `done`, `given up` (its
//! limit passed) or `cancelled` (the person stopped the start, or the start itself is gone).

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use crate::event::SessionAgent;
use crate::start_timing::{self, Timing};

/// How often a wait looks whether its start was stopped.
const STOP_POLL: Duration = Duration::from_millis(250);

type Stopped = Arc<dyn Fn() -> bool + Send + Sync>;

tokio::task_local! {
    static STOPPED: Stopped;
}

/// Runs a launch whose waits end as soon as `stopped` says so.
pub(crate) async fn unless<F: Future>(stopped: Stopped, launch: F) -> F::Output {
    STOPPED.scope(stopped, launch).await
}

/// What `signed_in` answers, waited for at most `limit`. None: it did not come in time, or the start was stopped.
/// A sign-in that is there already is no wait.
pub async fn until_signed_in<T>(agent: SessionAgent, limit: Duration, signed_in: impl Future<Output = T>) -> Option<T> {
    tokio::pin!(signed_in);
    if let Some(there) = futures::FutureExt::now_or_never(&mut signed_in) {
        return Some(there);
    }
    let mut waiting = Waiting::begin(agent);
    let stopped = async {
        let Ok(stopped) = STOPPED.try_with(Clone::clone) else {
            return std::future::pending().await;
        };
        while !stopped() {
            tokio::time::sleep(STOP_POLL).await;
        }
    };
    tokio::select! {
        biased;
        () = stopped => None,
        there = &mut signed_in => {
            waiting.outcome = "done";
            Some(there)
        }
        () = tokio::time::sleep(limit) => {
            waiting.outcome = "given up";
            None
        }
    }
}

/// One wait. Its end is told when it drops, so a start that goes away tells it too.
struct Waiting {
    agent: SessionAgent,
    began: Instant,
    timing: Option<Timing>,
    outcome: &'static str,
}

impl Waiting {
    fn begin(agent: SessionAgent) -> Waiting {
        eprintln!(
            "nexus-host: {} waits for the person's sign-in",
            crate::driver::label(agent)
        );
        let timing = start_timing::current();
        if let Some(timing) = &timing {
            timing.mark("launch checks");
        }
        Waiting {
            agent,
            began: Instant::now(),
            timing,
            outcome: "cancelled",
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let took = self.began.elapsed();
        if let Some(timing) = &self.timing {
            timing.mark("sign-in");
            timing.waited_for_person(took);
        }
        eprintln!(
            "nexus-host: {} waited {} for the person's sign-in: {}",
            crate::driver::label(self.agent),
            start_timing::span(took),
            self.outcome
        );
    }
}

#[cfg(test)]
#[path = "sign_in_wait_tests.rs"]
mod tests;
