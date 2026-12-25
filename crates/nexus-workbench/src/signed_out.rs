//! The end of an account on a computer whose service runs on: a sign-out, or another person's sign-in. Every agent of a
//! session that belongs to an account stops, with the processes of its run ([`crate::run_mark`]), because each holds that account's keys.
//! Sessions with no account ([`SessionScope::is_local`]) go on.
//!
//! - **The host still has the account meanwhile**, so Gateway hears that each run ended. The host changes the account
//!   before it drops the [`AccountStop`], and until then no agent of an account starts.
//! - **Nothing goes on by itself later.** A cut turn ends with [`NoticeKind::SignedOut`], which no restart resumes. Its
//!   session and those above it are halted first (`linked::halts`), so a result or a message from another session starts
//!   none of them. The messages that an agent did not read stay for the person (`kept_line`).
//! - **One that does not end is named**, and Nexus goes on trying to end it.

use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use crate::event::NoticeKind;
use crate::session_scope::SessionScope;
use crate::{Live, StopReason, Workbench, process};

pub(crate) const SIGNED_OUT: &str = "Stopped when Nexus signed out.";
/// Why a session of an account does not start now.
pub(crate) const SIGNING_OUT: &str = "Nexus is signing out. Sign in, then send your message again.";

/// How long a host waits for the agents: the stop's own steps, then the look for what they left running.
pub const LIMIT: Duration = process::GRACE
    .saturating_add(process::TERM_GRACE)
    .saturating_add(Duration::from_secs(5));
/// The wait between two tries to end an agent that is still there.
const AGAIN: Duration = Duration::from_secs(5);

/// The agents of the accounts are stopped, and none starts until this is dropped.
pub struct AccountStop {
    workbench: Workbench,
    still_running: Vec<String>,
}

impl AccountStop {
    /// Stops every running or starting agent of a session that belongs to an account, and waits for their end for at
    /// most `limit` ([`LIMIT`]).
    pub async fn begin(workbench: &Workbench, limit: Duration) -> AccountStop {
        // Before the look: an agent that registers later sees it.
        workbench.inner.accounts_ending.fetch_add(1, SeqCst);
        let mut stop = AccountStop {
            workbench: workbench.clone(),
            still_running: Vec::new(),
        };
        let mut lives = workbench.all_live();
        lives.retain(|(_, live)| !SessionScope::decode(&live.scope).is_local());
        for (id, live) in &lives {
            // Bound first: a halt reads the log, and never under a run's lock.
            let working = live.state().has_open_turn();
            if working && let Err(error) = workbench.halt_up(id) {
                eprintln!("nexus-workbench: {id}: {error}");
            }
        }
        for (_, live) in &lives {
            workbench.stop_live(live, StopReason::SignOut, None);
        }
        let deadline = tokio::time::Instant::now() + limit;
        let waits = lives.into_iter().map(|(id, live)| async move {
            let mut exited = live.exited.clone();
            // An error: the run ended before it had a process.
            let ended = tokio::time::timeout_at(deadline, exited.wait_for(|done| *done))
                .await
                .is_ok();
            (!ended).then_some((id, live))
        });
        for (id, live) in futures::future::join_all(waits).await.into_iter().flatten() {
            eprintln!("nexus-workbench: {id}: its agent did not end in time.");
            stop.still_running.push(id);
            nexus_task::spawn(keep_ending(live));
        }
        stop
    }

    /// The sessions whose agent, or something it left running, did not end in time.
    pub fn still_running(&self) -> &[String] {
        &self.still_running
    }
}

impl Drop for AccountStop {
    fn drop(&mut self) {
        self.workbench.inner.accounts_ending.fetch_sub(1, SeqCst);
    }
}

pub(crate) fn notice() -> crate::event::WbEvent {
    NoticeKind::SignedOut.notice(SIGNED_OUT)
}

/// Whether `scope`'s agents may not start now. Read it under the lock of the running agents, where one registers.
pub(crate) fn ending(workbench: &Workbench, scope: &str) -> bool {
    workbench.inner.accounts_ending.load(SeqCst) > 0 && !SessionScope::decode(scope).is_local()
}

/// Until the run ended. What an exited agent left running is ended by the task that reaped it.
async fn keep_ending(live: Arc<Live>) {
    let mut exited = live.exited.clone();
    while tokio::time::timeout(AGAIN, exited.wait_for(|done| *done))
        .await
        .is_err()
    {
        let pid = {
            let state = live.state();
            state.pid.filter(|_| !state.reaped)
        };
        process::kill(pid);
    }
}
