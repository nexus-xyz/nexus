//! An update replaces the program of an agent, and no turn may run on it meanwhile. The look for a turn and the hold
//! are one step, under the locks that admit turns ([`crate::lease`]). So a turn is there before the look, which then
//! refuses, or it comes after the hold and waits for its end.
//!
//! An agent that runs with nothing to do ends first: it would go on with the old program, and Windows replaces no file
//! that runs. Its session's next message starts the new one.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

use crate::event::SessionAgent;
use crate::{Live, LiveState, StopReason, Workbench, lease};

/// How long an idle agent has to end. It is killed long before that.
const ENDS_IN: Duration = Duration::from_secs(30);

/// The agents that are replaced now.
pub(crate) type Replacing = watch::Sender<HashSet<SessionAgent>>;

/// While it lives, `agent` is replaced: no turn begins on it, and no process of it starts.
pub struct Replaces {
    workbench: Workbench,
    agent: SessionAgent,
    ending: Vec<Arc<Live>>,
}

/// Holds back every turn on `agent`, and ends its idle processes. None while a session of any organization works on it:
/// a turn, one that waits for the person, or work that the agent left running.
pub fn begin(workbench: &Workbench, agent: SessionAgent) -> Option<Replaces> {
    let outside = workbench.outside();
    let ending: Vec<Arc<Live>> = {
        let lives = workbench.inner.live.lock().unwrap_or_else(|p| p.into_inner());
        let sessions = lease::try_lock(&lives);
        let lease = workbench.lease_of(&sessions, outside);
        let mut on_agent = sessions.iter().filter(|session| session.live.agent == agent);
        if on_agent.clone().any(|session| lease.holds(session.id, |_| true)) {
            return None;
        }
        // One update at a time replaces an agent.
        if !workbench
            .inner
            .replacing
            .send_if_modified(|agents| agents.insert(agent))
        {
            return None;
        }
        on_agent
            .by_ref()
            .filter_map(|session| lives.get(session.id).cloned())
            .collect()
    };
    for live in &ending {
        workbench.stop_live(live, StopReason::Idle, None);
    }
    Some(Replaces {
        workbench: workbench.clone(),
        agent,
        ending,
    })
}

impl Replaces {
    /// Waits until the idle processes of the agent ended.
    pub async fn ready(&self) {
        let ended = self.ending.iter().map(|live| {
            let mut exited = live.exited.clone();
            async move { exited.wait_for(|done| *done).await.is_ok() }
        });
        let _ = tokio::time::timeout(ENDS_IN, futures::future::join_all(ended)).await;
    }
}

impl Drop for Replaces {
    fn drop(&mut self) {
        self.workbench.inner.replacing.send_modify(|agents| {
            agents.remove(&self.agent);
        });
    }
}

/// Whether the process of `live` ends for an update, so its session's next turn waits for the next process. Read under
/// the lock of `state`, as [`begin`] holds it. A launch that waits has no process yet, and keeps its first turn.
pub(crate) fn ends(workbench: &Workbench, live: &Live, state: &LiveState) -> bool {
    state.spawned && workbench.inner.replacing.borrow().contains(&live.agent)
}

/// A launch waits here until nobody replaces its agent. False: the person stopped it meanwhile.
pub(crate) async fn lets_start(workbench: &Workbench, live: &Live) -> bool {
    let mut replacing = workbench.inner.replacing.subscribe();
    tokio::select! {
        biased;
        () = live.launch_stop.notified() => false,
        _ = replacing.wait_for(|agents| !agents.contains(&live.agent)) => true,
    }
}
