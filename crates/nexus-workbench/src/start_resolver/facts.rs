//! What the start resolver knows about the machine, the project and the person when it fills in a start.

use nexus_protocol::rows::Place;
use nexus_protocol::start::StartIntent;
use serde_json::Value;

use crate::agent_models::Model;
use crate::event::SessionAgent;
use crate::project_defaults::ProjectDefaults;
use crate::provider::{InstanceId, Provider, ProviderSet, ProviderSettings};

/// Everything a start depends on, read before it is resolved. The rules themselves read nothing.
#[derive(Debug, Clone, Default)]
#[cfg_attr(test, derive(serde::Deserialize), serde(rename_all = "camelCase"))]
pub struct StartFacts {
    /// The agents this machine can offer. One it does not know is not here.
    pub agents: Vec<AgentFacts>,
    /// Gateway's usable chat models: what Nexus's own agent runs, and OpenCode on the organization's budget.
    pub gateway_models: Vec<Model>,
    /// The organization lets sessions run on a person's own plan. False when that is not known.
    pub plans_allowed: bool,
    /// Gateway did not say if it lets them. A plan that the caller asks for is not refused then: the launch checks it.
    #[cfg_attr(test, serde(default))]
    pub plans_unheard: bool,
    /// Gateway's answer to `GET /v1/agents/access`. None: it gave none.
    pub access: Option<Value>,
    /// The plan accounts on this computer, each agent's own sign-in too.
    #[cfg_attr(test, serde(default))]
    pub accounts: Vec<PlanAccount>,
    /// The agents this computer is signed in to a plan of.
    pub signed_in: Vec<SessionAgent>,
    /// No Nexus account: sessions run on the agent's own plan or on a saved provider.
    pub signed_out: bool,
    /// The providers saved on this computer, which run only without a Nexus account.
    pub providers: Vec<SavedProvider>,
    /// This machine is a cloud machine. The folder on it is another session's, so each start gets its own worktree.
    pub on_cloud_machine: bool,
    /// The person can start a cloud machine from here now.
    pub cloud: bool,
    pub project: ProjectFacts,
    /// What the person last picked, in the shape the desktop saves it (`newSession` in its settings).
    #[cfg_attr(test, serde(default))]
    pub picks: Value,
    /// The place the person keeps for this project's new sessions.
    #[cfg_attr(test, serde(default))]
    pub kept_place: Option<Place>,
}

/// An account that sessions of `agent` can run on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    test,
    derive(serde::Deserialize),
    serde(rename_all = "camelCase", default = "own_sign_in")
)]
pub struct PlanAccount {
    pub agent: SessionAgent,
    /// Empty: the agent's own sign-in.
    pub id: String,
    pub signed_out: bool,
    /// New sessions start on it now.
    pub starts: bool,
}

#[cfg(test)]
fn own_sign_in() -> PlanAccount {
    PlanAccount {
        agent: SessionAgent::Claude,
        id: String::new(),
        signed_out: false,
        starts: false,
    }
}

#[derive(Debug, Clone)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub struct AgentFacts {
    pub agent: SessionAgent,
    pub installed: bool,
    /// Its own models. Empty when they are not known.
    pub models: Vec<Model>,
    /// `models` has every model the agent takes.
    #[cfg_attr(test, serde(default))]
    pub complete: bool,
}

#[derive(Debug, Clone)]
#[cfg_attr(test, derive(serde::Deserialize))]
pub struct SavedProvider {
    pub id: InstanceId,
    pub name: String,
    pub agents: Vec<SessionAgent>,
    /// A server's own models. None: the provider runs the agent's.
    pub models: Option<Vec<String>>,
}

impl SavedProvider {
    /// The providers that `settings` name, in the order Settings lists them.
    pub fn list(settings: &ProviderSettings) -> Vec<SavedProvider> {
        let set = ProviderSet::from_settings(settings, &Default::default(), None, true);
        let of = |provider: &dyn Provider| SavedProvider {
            id: provider.id().clone(),
            name: provider.name(),
            agents: provider.agents(),
            models: settings
                .servers
                .iter()
                .find(|server| &server.id == provider.id())
                .map(|server| server.models.clone()),
        };
        set.iter().map(of).collect()
    }
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(test, derive(serde::Deserialize), serde(rename_all = "camelCase"))]
pub struct ProjectFacts {
    pub git: bool,
    /// What a worktree can start from, the repository's own default first. Empty: no commit yet.
    pub bases: Vec<String>,
    pub remotes: Vec<String>,
    /// The folder is a copy of a Gateway project's repository.
    pub in_gateway: bool,
    #[cfg_attr(test, serde(default))]
    pub defaults: ProjectDefaults,
}

impl StartFacts {
    /// A session is on the account that `intent` names already, whatever became of the account since.
    pub(super) fn bind(&mut self, intent: &StartIntent) {
        let agent = intent.agent.as_deref().and_then(SessionAgent::parse);
        let (Some(id), Some(agent)) = (&intent.plan_account, agent) else {
            return;
        };
        self.accounts
            .retain(|account| account.agent != agent || account.id != *id);
        self.accounts.push(PlanAccount {
            agent,
            id: id.clone(),
            signed_out: false,
            starts: false,
        });
    }

    pub(super) fn agent(&self, agent: SessionAgent) -> Option<&AgentFacts> {
        self.agents.iter().find(|facts| facts.agent == agent)
    }

    pub(super) fn installed(&self, agent: SessionAgent) -> bool {
        self.agent(agent).is_some_and(|facts| facts.installed)
    }

    /// The person's last pick at `path`.
    pub(super) fn pick(&self, path: &[&str]) -> Option<&str> {
        path.iter().try_fold(&self.picks, |value, key| value.get(key))?.as_str()
    }
}
