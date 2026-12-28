//! An agent of this computer is installed or updated. The host may not stop meanwhile: that would cut the installer
//! halfway, and the agent could be gone. So each one is a claim on the machine ([`lease::Work::Install`]), and none
//! begins once the host makes way for a newer one.
//!
//! An update replaces the program of an agent, and no turn may run on it meanwhile. The look for a turn and the hold
//! are one step, under the locks that admit turns ([`crate::lease`]). So a turn is there before the look, which then
//! refuses, or it comes after the hold and waits for its end.
//!
//! An agent that runs with nothing to do ends first: it would go on with the old program, and Windows replaces no file
//! that runs. Its session's next message starts the new one.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

use crate::event::SessionAgent;
use crate::lease::{Claim, Work};
use crate::{Live, LiveState, StopReason, Workbench, lease, now_ms};

/// How long an idle agent has to end. It is killed long before that.
const ENDS_IN: Duration = Duration::from_secs(30);

/// The agents that are installed or updated now.
pub(crate) type Installs = watch::Sender<HashMap<SessionAgent, Install>>;

pub(crate) struct Install {
    /// An update: the agent's program is there, and changes.
    replaces: bool,
    /// Epoch ms.
    since: i64,
}

/// Why an install or an update does not begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// A session works on the agent, or another install of it runs.
    InUse,
    /// The host stops, such as for its own update.
    HostStops,
}

/// While it lives, the host waits for the install of `agent`. For an update, no turn begins on the agent either, and no
/// process of it starts.
pub struct Replaces {
    workbench: Workbench,
    agent: SessionAgent,
    ending: Vec<Arc<Live>>,
}

/// Holds the host for the install of `agent`, which is not there yet.
pub fn installs(workbench: &Workbench, agent: SessionAgent) -> Result<Replaces, Refused> {
    let _lives = workbench.inner.live.lock().unwrap_or_else(|p| p.into_inner());
    holds(workbench, agent, false)?;
    Ok(Replaces {
        workbench: workbench.clone(),
        agent,
        ending: Vec::new(),
    })
}

/// Notes the install. The caller holds the `live` lock, as [`Workbench::reserve`] does.
fn holds(workbench: &Workbench, agent: SessionAgent, replaces: bool) -> Result<(), Refused> {
    if workbench.admission_closed().is_some() {
        return Err(Refused::HostStops);
    }
    // One at a time installs an agent.
    let added = workbench.inner.admission.installs.send_if_modified(|installs| {
        let free = !installs.contains_key(&agent);
        if free {
            let since = now_ms();
            installs.insert(agent, Install { replaces, since });
        }
        free
    });
    if added { Ok(()) } else { Err(Refused::InUse) }
}

/// The claims of the installs that run. No session owns them.
pub(crate) fn claims(workbench: &Workbench) -> Vec<Claim> {
    let installs = workbench.inner.admission.installs.borrow();
    let claim = |(agent, install): (&SessionAgent, &Install)| {
        let mut claim = Claim::titled("", Work::Install, name(*agent));
        claim.since = Some(install.since);
        claim
    };
    installs.iter().map(claim).collect()
}

/// The agent's name, for the person.
pub fn name(agent: SessionAgent) -> &'static str {
    let coding = agent.coding();
    coding.map_or("The agent", |coding| coding.entry().identity.name)
}

/// Holds the host and every turn on `agent`, and ends its idle processes. Refused while a session of any organization
/// works on it: a turn, one that waits for the person, or work that the agent left running.
pub fn begin(workbench: &Workbench, agent: SessionAgent) -> Result<Replaces, Refused> {
    let outside = workbench.outside();
    let ending: Vec<Arc<Live>> = {
        let lives = workbench.inner.live.lock().unwrap_or_else(|p| p.into_inner());
        let sessions = lease::try_lock(&lives);
        let lease = workbench.lease_of(&sessions, outside);
        let mut on_agent = sessions.iter().filter(|session| session.live.agent == agent);
        if on_agent.clone().any(|session| lease.holds(session.id, |_| true)) {
            return Err(Refused::InUse);
        }
        holds(workbench, agent, true)?;
        on_agent
            .by_ref()
            .filter_map(|session| lives.get(session.id).cloned())
            .collect()
    };
    for live in &ending {
        workbench.stop_live(live, StopReason::Idle, None);
    }
    Ok(Replaces {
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
        self.workbench.inner.admission.installs.send_modify(|installs| {
            installs.remove(&self.agent);
        });
    }
}

fn replaces(installs: &HashMap<SessionAgent, Install>, agent: SessionAgent) -> bool {
    installs.get(&agent).is_some_and(|install| install.replaces)
}

/// Whether the process of `live` ends for an update, so its session's next turn waits for the next process. Read under
/// the lock of `state`, as [`begin`] holds it. A launch that waits has no process yet, and keeps its first turn.
pub(crate) fn ends(workbench: &Workbench, live: &Live, state: &LiveState) -> bool {
    state.spawned && replaces(&workbench.inner.admission.installs.borrow(), live.agent)
}

/// A launch waits here until nobody replaces its agent. False: the person stopped it meanwhile.
pub(crate) async fn lets_start(workbench: &Workbench, live: &Live) -> bool {
    let mut installs = workbench.inner.admission.installs.subscribe();
    tokio::select! {
        biased;
        () = live.launch_stop.notified() => false,
        _ = installs.wait_for(|installs| !replaces(installs, live.agent)) => true,
    }
}
