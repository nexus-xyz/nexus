//! `agentInstalls`: this host installs and updates the agents of the person's own computer (docs/protocol, "Agents").
//! An app names the agent and never a command. The maker's installer does the work ([`local_agents::install`]), or the
//! agent's own updater ([`local_agents::update`]).

use std::collections::HashSet;
use std::sync::Arc;

use nexus_client::local_agents::install::Failure;
use nexus_protocol::agent_installs::{
    AgentInstallRun, AgentUpdate, ByHand, CancelAgentInstallArgs, InstallAgentAnswer, InstallAgentArgs, InstallKind,
    InstallRunState,
};
use nexus_protocol::agents::{AgentAbility, InstallState};
use nexus_protocol::args::Empty;
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_workbench::agent_launch;
use nexus_workbench::agent_login::strip_ansi;
use nexus_workbench::event::SessionAgent;
use tokio::sync::{Notify, watch};

use super::super::calls::{Answer, Client, args, failed, ok, read};
use super::{Agents, Ask, Held, Reading, named};
use crate::agent_releases;
use crate::server::{Peer, Server};

pub(in super::super) const COMMANDS: &[&str] = &[ops::InstallAgent::INFO.name, ops::CancelAgentInstall::INFO.name];

/// The longest line of an installer that an app sees.
const LINE: usize = 200;

/// Whether an app at `peer` installs agents here: one on the person's own computer, and no other.
pub(in super::super) fn offered(server: &Server, peer: Peer) -> bool {
    peer == Peer::Local && server.local.is_some()
}

/// How an installed agent is updated here.
#[derive(Clone, Debug)]
pub(crate) struct Update {
    pub(crate) command: Option<String>,
    /// None: this host can run it.
    pub(crate) by_hand: Option<ByHand>,
}

/// An install or an update, and the way to stop it.
pub(super) struct Run {
    pub(super) shown: AgentInstallRun,
    cancel: Arc<Notify>,
}

impl Run {
    fn runs(&self) -> bool {
        self.shown.state == InstallRunState::Running
    }
}

/// The agents whose files change now. No session starts one of them until that is over.
#[derive(Clone, Default)]
pub(crate) struct Replacing(Arc<watch::Sender<HashSet<SessionAgent>>>);

/// While it lives, its agent is replaced.
struct Replaces {
    all: Replacing,
    agent: SessionAgent,
}

impl Replacing {
    fn begins(&self, agent: SessionAgent) -> Replaces {
        self.0.send_modify(|agents| {
            agents.insert(agent);
        });
        Replaces {
            all: self.clone(),
            agent,
        }
    }

    /// Waits until nobody replaces `agent`.
    pub(crate) async fn is_over(&self, agent: SessionAgent) {
        let _ = self.0.subscribe().wait_for(|agents| !agents.contains(&agent)).await;
    }
}

impl Drop for Replaces {
    fn drop(&mut self) {
        self.all.0.send_modify(|agents| {
            agents.remove(&self.agent);
        });
    }
}

fn refused(code: &str, message: impl Into<String>) -> ErrorObject {
    ErrorObject::new(code, message).with_param("agent")
}

fn name(agent: SessionAgent) -> &'static str {
    agent
        .coding()
        .map_or("The agent", |coding| coding.entry().identity.name)
}

impl Held {
    pub(super) fn installs(&self) -> bool {
        self.run.as_ref().is_some_and(Run::runs)
    }

    /// The newer version of `agent`, when there is a way to it.
    pub(super) fn newer(&self, agent: SessionAgent) -> Option<AgentUpdate> {
        let current = self.install.as_ref().filter(|_| self.installed())?.version.as_deref()?;
        let latest = self
            .latest
            .as_ref()
            .filter(|latest| self.declined.as_ref() != Some(latest))?;
        let update = self.update.as_ref()?;
        agent_releases::updates(agent.coding()?, current, latest).then(|| AgentUpdate {
            version: latest.clone(),
            command: update.command.clone(),
            by_hand: update.by_hand.clone(),
        })
    }

    fn missing(&self) -> bool {
        self.install
            .as_ref()
            .is_some_and(|install| install.state == InstallState::Missing)
    }

    /// What `installAgent` can do for `agent` while no other install runs.
    pub(super) fn installs_with(&self, agent: SessionAgent) -> Option<AgentAbility> {
        if self.missing() {
            return Some(AgentAbility::Install);
        }
        let by_app = |update: &AgentUpdate| update.by_hand.is_none();
        self.newer(agent).filter(by_app).map(|_| AgentAbility::Update)
    }

    /// What `installAgent` does now: an install, or an update to a version.
    fn next(&self, agent: SessionAgent) -> Answer<Option<String>> {
        if self.missing() {
            return Ok(None);
        }
        let name = name(agent);
        let Some(update) = self.newer(agent) else {
            let message = format!("There is nothing to install or update for {name} now.");
            return Err(refused("invalid_request", message));
        };
        match update.by_hand {
            None => Ok(Some(update.version)),
            Some(ByHand::NeedsPassword) => Err(refused(
                "password_needed",
                format!("The update of {name} needs an administrator's password. Run its command in a terminal."),
            )),
            Some(_) => Err(refused(
                "invalid_request",
                format!("Another program installed {name}, and updates it."),
            )),
        }
    }
}

impl Agents {
    /// Whether an install or an update runs. The service stays up for it.
    pub(crate) fn installs(&self) -> bool {
        self.held().values().any(Held::installs)
    }

    /// Asks the agent's maker for a newer version, after a read. It keeps no read waiting.
    pub(super) async fn looks_for_update(self, server: Arc<Server>, agent: SessionAgent, ask: Ask) {
        let latest = self.programs.latest(&server, agent, ask).await;
        if let Some(held) = self.held().get_mut(&agent) {
            held.latest = latest;
        }
        self.moved();
    }

    /// Follows the installer to its end. The caller put the [`Run`] in its place.
    async fn installs_agent(
        self,
        server: Arc<Server>,
        agent: SessionAgent,
        to: Option<String>,
        cancel: Arc<Notify>,
        replaces: Option<Replaces>,
    ) {
        let kind = if to.is_some() {
            InstallKind::Update
        } else {
            InstallKind::Install
        };
        let known = self.clone();
        let said = Arc::new(move |line: &str| known.says(agent, line));
        let ended = tokio::select! {
            ended = self.programs.install(&server, agent, kind, said) => Some(ended),
            () = cancel.notified() => None,
        };
        drop(replaces);
        agent_launch::forget_version(agent);
        let (programs, on) = (self.programs.clone(), server.clone());
        let reading = nexus_task::spawn_blocking(move || programs.read(&on, agent, Ask::Check));
        let reading = reading.await.ok();
        if let Some(held) = self.held().get_mut(&agent) {
            if let Some(reading) = &reading {
                held.took(reading, super::super::now());
                // A read that runs now can have begun before the installer ended.
                held.again |= held.reads;
            }
            held.ended(agent, ended, to, reading.as_ref());
        }
        self.moved();
    }

    fn says(&self, agent: SessionAgent, line: &str) {
        let line: String = strip_ansi(line).trim().chars().take(LINE).collect();
        if line.is_empty() {
            return;
        }
        if let Some(run) = self.held().get_mut(&agent).and_then(|held| held.run.as_mut()) {
            run.shown.stage = Some(line);
        }
        self.moved();
    }
}

impl Held {
    fn ended(
        &mut self,
        agent: SessionAgent,
        ended: Option<Result<(), Failure>>,
        to: Option<String>,
        reading: Option<&Reading>,
    ) {
        let there = reading.is_some_and(|reading| reading.local.installed);
        let Some(run) = &mut self.run else { return };
        let last = run.shown.stage.take();
        let error = match ended {
            None => {
                run.shown.state = InstallRunState::Cancelled;
                return;
            }
            // An installer can fail after its work, such as when it could not change the person's shell profile.
            Some(Ok(()) | Err(_)) if to.is_none() && there => None,
            Some(Ok(())) if to.is_some() => None,
            Some(Err(Failure::NeedsPassword)) => Some(ErrorObject::new(
                "password_needed",
                format!(
                    "The installer of {} needs an administrator's password. Run its command in a terminal.",
                    name(agent)
                ),
            )),
            Some(Err(Failure::Said(reason))) => Some(ErrorObject::new("install_failed", reason)),
            // A download that fails in `curl … | sh` ends well: only its last line has the reason.
            Some(Ok(())) => {
                let said = last.map_or(String::new(), |last| format!(" It said: {last}"));
                let message = format!("The installer ended, but {} is not there.{said}", name(agent));
                Some(ErrorObject::new("install_failed", message))
            }
        };
        run.shown.state = if error.is_none() {
            InstallRunState::Done
        } else {
            InstallRunState::Failed
        };
        let done = error.is_none();
        run.shown.error = error;
        // The updater ended well and kept the old version: the person can follow a slower channel. It is no news again.
        if done && to.is_some() && self.newer(agent).is_some() {
            self.declined = to;
        }
    }
}

impl Client {
    pub(in super::super) async fn change_installs(&self, call: Call) -> Answer {
        match call.call.as_str() {
            name if name == ops::InstallAgent::INFO.name => self.install_agent(call).await,
            _ => self.cancel_install(call),
        }
    }

    async fn install_agent(&self, call: Call) -> Answer {
        let InstallAgentArgs { agent, .. } = args::<ops::InstallAgent>(call.args)?;
        let agent = named(&self.server, &agent)?;
        let known = &self.server.hub.agents;
        let cancel = Arc::new(Notify::new());
        let (shown, to, before) = {
            let mut all = known.held();
            // Two at once can write to the same folder.
            if all.values().any(Held::installs) {
                let message = "An agent is being installed or updated already. Wait for it, or cancel it.";
                return Err(refused("install_running", message));
            }
            let held = all.entry(agent).or_default();
            let to = held.next(agent)?;
            let shown = AgentInstallRun {
                id: format!("in_{}", uuid::Uuid::now_v7().simple()),
                kind: if to.is_some() {
                    InstallKind::Update
                } else {
                    InstallKind::Install
                },
                state: InstallRunState::Running,
                stage: None,
                error: None,
            };
            let run = Run {
                shown: shown.clone(),
                cancel: cancel.clone(),
            };
            (shown, to, held.run.replace(run))
        };
        let replaces = match to.is_some().then(|| self.replaces(agent)) {
            None => None,
            Some(replaces) => match replaces.await {
                Ok(replaces) => replaces,
                Err(error) => {
                    known.held().entry(agent).or_default().run = before;
                    known.moved();
                    return Err(error);
                }
            },
        };
        known.moved();
        nexus_task::spawn(
            known
                .clone()
                .installs_agent(self.server.clone(), agent, to, cancel, replaces),
        );
        ok::<ops::InstallAgent>(&InstallAgentAnswer { run: shown })
    }

    /// Holds back the sessions that would start `agent`. Refused while one runs a turn on it.
    async fn replaces(&self, agent: SessionAgent) -> Answer<Option<Replaces>> {
        // First the hold, then the look: a turn that starts between the two waits.
        let replaces = self.server.local.as_ref().map(|local| local.replacing().begins(agent));
        let runs = read(self.workbench(), move |workbench| {
            agent_launch::runs_turn(workbench, agent).map_err(|error| failed(error.to_string()))
        });
        match runs.await? {
            true => Err(refused(
                "agent_in_use",
                format!(
                    "A session runs a turn on {}. Update it when the turn is over.",
                    name(agent)
                ),
            )),
            false => Ok(replaces),
        }
    }

    fn cancel_install(&self, call: Call) -> Answer {
        let CancelAgentInstallArgs { run: id, .. } = args::<ops::CancelAgentInstall>(call.args)?;
        let all = self.server.hub.agents.held();
        let mut runs = all.values().filter_map(|held| held.run.as_ref());
        let Some(run) = runs.find(|run| run.shown.id == id && run.runs()) else {
            return Err(ErrorObject::new("install_not_running", "The install is over.").with_param("run"));
        };
        run.cancel.notify_one();
        ok::<ops::CancelAgentInstall>(&Empty {})
    }
}
