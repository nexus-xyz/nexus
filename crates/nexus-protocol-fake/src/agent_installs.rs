//! The `agentInstalls` operations. An install or update runs until the next `checkAgents`, which ends it well, or until
//! `cancelAgentInstall`.

use nexus_protocol::agent_installs::{
    AgentInstallRun, ByHand, CancelAgentInstallArgs, InstallAgentArgs, InstallKind, InstallRunState,
};
use nexus_protocol::agents::{AgentAbility, AgentStatus, InstallState};
use nexus_protocol::error::ErrorObject;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, Effect, parse};

/// The version that an install gives.
const INSTALLED: &str = "1.0.0";

fn running(agent: &mut AgentStatus) -> Option<&mut AgentInstallRun> {
    let run = agent.install.run.as_mut();
    run.filter(|run| run.state == InstallRunState::Running)
}

/// What `installAgent` can do for `agent` while no other install runs.
fn offer(agent: &AgentStatus) -> Option<(AgentAbility, InstallKind)> {
    match (&agent.install.state, &agent.install.update) {
        (InstallState::Missing, _) => Some((AgentAbility::Install, InstallKind::Install)),
        (InstallState::Installed, Some(update)) if update.by_hand.is_none() => {
            Some((AgentAbility::Update, InstallKind::Update))
        }
        _ => None,
    }
}

impl FakeServer {
    /// `can` as it is now: nothing installs beside an install that runs.
    fn offer_installs(&mut self) {
        let busy = self.agents.iter_mut().any(|agent| running(agent).is_some());
        for agent in &mut self.agents {
            let offered = offer(agent).filter(|_| !busy);
            agent
                .can
                .retain(|can| ![AgentAbility::Install, AgentAbility::Update].contains(can));
            agent.can.extend(offered.map(|(ability, _)| ability));
        }
    }

    pub(crate) fn install_agent(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: InstallAgentArgs = parse(args)?;
        let refused = |code: &str, message: &str| ErrorObject::new(code, message).with_param("agent");
        if self.agents.iter_mut().any(|agent| running(agent).is_some()) {
            return Err(refused("install_running", "An install runs already."));
        }
        let agent = self.agents.iter_mut().find(|agent| agent.agent == args.agent);
        let agent = agent.ok_or_else(|| refused("invalid_request", "There is no such agent."))?;
        let update = agent.install.update.as_ref();
        if update.is_some_and(|update| update.by_hand == Some(ByHand::NeedsPassword)) {
            return Err(refused("password_needed", "The update needs a password."));
        }
        let (_, kind) = offer(agent).ok_or_else(|| refused("invalid_request", "There is nothing to install."))?;
        self.installs += 1;
        let run = AgentInstallRun {
            id: format!("in_{}", self.installs),
            kind,
            state: InstallRunState::Running,
            stage: Some("Downloading".into()),
            error: None,
        };
        agent.install.run = Some(run.clone());
        self.offer_installs();
        after.push(Effect::Agents);
        Ok(json!({ "run": run }))
    }

    pub(crate) fn cancel_install(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: CancelAgentInstallArgs = parse(args)?;
        let mut runs = self.agents.iter_mut().filter_map(running);
        let Some(run) = runs.find(|run| run.id == args.run) else {
            return Err(ErrorObject::new("install_not_running", "The install is over.").with_param("run"));
        };
        (run.state, run.stage) = (InstallRunState::Cancelled, None);
        self.offer_installs();
        after.push(Effect::Agents);
        Ok(json!({}))
    }

    /// The install that runs ends well.
    pub(crate) fn install_ends(&mut self) {
        let Some(agent) = self.agents.iter_mut().find_map(|agent| {
            let run = running(agent)?;
            (run.state, run.stage) = (InstallRunState::Done, None);
            Some(agent)
        }) else {
            return;
        };
        let update = agent.install.update.take();
        agent.install.version = Some(update.map_or(INSTALLED.into(), |update| update.version));
        agent.install.state = InstallState::Installed;
        agent.install.command = None;
        self.offer_installs();
    }
}
